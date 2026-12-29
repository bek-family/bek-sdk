//! One app, run as the phone runs it, its page drawn as the phone draws
//! it: what a person does to it, its new builds, and what it shows.

use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use apphost::{
    AlarmState, App, Cameras, Canned, Engine, Glance, GlanceAsk, Manifest, Network, Notice, Offer,
    PhoneView, Picked, Setup, System,
};
use page::Motion;
use render::{Canvas, Color, Fonts};
use serde::Serialize;

use crate::calling::Calling;
use crate::camera::Camera;
use crate::films;
use crate::inspect::{self, Node};
use crate::log::{Log, Source};
use crate::media::Media;
use crate::recorder::Recorder;
use crate::settings::Settings;
use crate::sharing;
use crate::store::Store;
use crate::watch::Watch;

/// How often the component and the app's own files are looked at.
const WATCH_EVERY: Duration = Duration::from_millis(250);
/// How long a frame of a page that moves by itself stays, as on the phone.
const FRAME: Duration = Duration::from_millis(16);
/// The longest a screen waits for the pictures the app has made for it.
const PATIENCE: Duration = Duration::from_secs(10);
/// How many times over a page is drawn again at once for what its app does
/// as it is told what shows of it.
const SHOWINGS: usize = 8;
/// How far apart two fingers are put down for a pinch, in the page's pixels.
const FINGERS_APART: f32 = 100.0;
/// How far they turn between two moves at most, in degrees.
const TURNED_AT_ONCE: f32 = 45.0;
/// The color under a page that paints none: the phone's, in each theme.
const LIGHT_BASE: Color = Color::WHITE;
const DARK_BASE: Color = Color::BLACK;

/// What a person does.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// A tap at a place on the page.
    Tap {
        x: f32,
        y: f32,
    },
    /// A finger held at a place on the page, and lifted.
    Hold {
        x: f32,
        y: f32,
    },
    /// What is under `(x, y)` scrolled by `(dx, dy)`: positive `dy` shows
    /// what is further down.
    Scroll {
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
    },
    /// A finger, now at `(x, y)`, moved by `(dx, dy)` since its last move:
    /// what is under it scrolled, or what it swipes moved with it.
    Drag {
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
    },
    /// A finger put down at a place on the page and kept there: what
    /// listens for a finger has it until `Release`, through every `Drag`.
    Press {
        x: f32,
        y: f32,
    },
    /// The finger lifted after moving: what it swiped far enough swiped.
    Release,
    /// Two fingers put down about a place on the page, moved until they are
    /// `scale` times as far apart and turned by `turn` degrees clockwise,
    /// and lifted.
    Pinch {
        x: f32,
        y: f32,
        scale: f32,
        turn: f32,
    },
    /// The phone's Back.
    Back,
    /// Text typed at the end of the field in focus.
    Type(String),
    Key(Key),
    /// The component read again and the app started again; its store kept.
    Reload,
    /// The app started again with its store emptied.
    Reset,
    /// The app opened by another with this (`launch`).
    OpenedWith(String),
    /// Something shared with it by another (`share`); none for something
    /// invented.
    Shared(Option<Offer>),
    /// The app shown another way.
    Set(Settings),
}

/// A key of the keyboard that is not a letter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// What is selected in the field in focus taken away, else the letter
    /// before its caret.
    Backspace,
    /// The field in focus sent, as a phone keyboard's action key does; a new
    /// line in a text area.
    Enter,
    /// Its caret moved; with `select`, what is selected stretched with it.
    Go { to: Motion, select: bool },
}

impl FromStr for Key {
    type Err = String;

    fn from_str(name: &str) -> Result<Self, String> {
        let (select, to) = name.strip_prefix("shift+").map_or((false, name), |to| (true, to));
        let to = match to {
            "backspace" if !select => return Ok(Key::Backspace),
            "enter" if !select => return Ok(Key::Enter),
            "left" => Motion::Left,
            "right" => Motion::Right,
            "start" => Motion::Start,
            "end" => Motion::End,
            _ => {
                return Err(format!(
                    "no key {name}: enter, backspace, left, right, start or end, \
                     the last four with shift+ before them too"
                ));
            }
        };
        Ok(Key::Go { to, select })
    }
}

/// How long the app's last start, update and drawing took, in
/// milliseconds, and how many updates it has had.
#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct Timing {
    pub start: f64,
    pub update: f64,
    pub draw: f64,
    pub updates: u64,
}

/// An app's name and title, from its manifest or its file.
#[derive(Clone, Debug, Serialize)]
pub struct Identity {
    pub name: String,
    pub title: String,
    pub component: PathBuf,
}

/// Where the app comes from and keeps its store.
pub struct Origin {
    pub identity: Identity,
    pub data: PathBuf,
    /// What it says about itself: what it may do more than draw, the
    /// origins it may reach, what it takes.
    pub manifest: Manifest,
    /// A test's answers in the network's place; none for the network itself.
    pub canned: Option<Canned>,
    /// The folder it is written in, whose own files (`ui/`, `i18n/`) it is
    /// given as they are now; else its package's.
    pub folder: Option<PathBuf>,
    /// The folder of fonts behind the phone's own typefaces, emoji among
    /// them, if it has one.
    pub fonts: Option<PathBuf>,
    /// The phone's calls, messages, contacts and place it is given, and
    /// its shared files (else a folder beside its store).
    pub phone: PhoneView,
    pub files: Option<PathBuf>,
    /// The phone's store, for a Store app.
    pub store: Option<Store>,
    /// The phone a Settings app is on; what the app is opened with, and
    /// what another app shares with it as it starts.
    pub system: Option<System>,
    pub opened_with: Option<String>,
    pub shared_with: Offer,
    /// The phone's camera, when a picture stands in for what it sees.
    pub camera: Option<Camera>,
    /// Whether the phone's pickers and its wallpaper are said to be there:
    /// what the app asks of them is logged, and nothing is picked.
    pub offers: bool,
}

pub struct Session {
    engine: Engine,
    origin: Origin,
    settings: Settings,
    app: Option<App>,
    /// Why the app is not running, when it is not.
    failure: Option<String>,
    fonts: Fonts,
    canvas: Canvas,
    log: Log,
    timing: Timing,
    watch: Watch,
    /// What the finger moving on the page does.
    drag: page::Drag,
    /// Where on the page a finger was put down or moved to last.
    finger: (f32, f32),
    /// The caret of the field in focus, and when the person last did
    /// anything.
    editor: page::Editor,
    acted: Instant,
    /// What was drawn last, to draw only what changed.
    drawn: page::Drawn,
    /// The time the page moves by, and when it is next to be drawn for what
    /// moves by itself.
    moves: page::Moves,
    moves_at: Option<Instant>,
    /// Its sound and its video.
    media: Media,
    /// The microphone, as a computer's preview has one, and the films.
    recorder: Recorder,
    /// Its call.
    calling: Calling,
}

impl Session {
    /// The app started, shown as `settings` say.
    #[must_use]
    pub fn new(engine: Engine, origin: Origin, settings: Settings, log: Log) -> Self {
        let folders = origin
            .folder
            .iter()
            .flat_map(|folder| package::resources::FOLDERS.map(|own| folder.join(own)));
        let watch = Watch::new(origin.identity.component.clone(), folders.collect());
        let (width, height) = settings.screen();
        let canvas = Canvas::new(width, height);
        let mut fonts = Fonts::new();
        if let Some(folder) = &origin.fonts {
            fonts.more_in(folder);
        }
        fonts.set_text_scale(settings.text_scale());
        let mut session = Self {
            engine,
            origin,
            settings,
            app: None,
            editor: page::Editor::new(Instant::now()),
            acted: Instant::now(),
            failure: None,
            fonts,
            canvas,
            log,
            timing: Timing::default(),
            watch,
            drag: page::Drag::default(),
            finger: (0.0, 0.0),
            drawn: page::Drawn::default(),
            moves: page::Moves::new(Instant::now()),
            moves_at: None,
            media: Media::default(),
            recorder: Recorder::default(),
            calling: Calling::default(),
        };
        session.start();
        session
    }

    /// Does what a person did; the app is then updated and drawn by
    /// `settle`.
    pub fn act(&mut self, action: Action) {
        match action {
            Action::Tap { x, y } => self.on_page(|page| page.tap((x, y))),
            Action::Hold { x, y } => self.on_page(|page| page.hold((x, y))),
            Action::Scroll { x, y, dx, dy } => self.on_page(|page| page.scroll((x, y), (dx, dy))),
            Action::Drag { x, y, dx, dy } => {
                self.finger = (x, y);
                self.on_page(|page| page.drag((x, y), (dx, dy)));
            }
            Action::Press { x, y } => {
                self.finger = (x, y);
                self.on_page(|page| page.press((x, y)));
            }
            Action::Release => {
                if let Some(app) = &mut self.app {
                    self.drag.released(app.page().0);
                }
            }
            Action::Pinch { x, y, scale, turn } => {
                self.on_page(|page| page.pinch((x, y), scale, turn));
            }
            Action::Back => self.back(),
            Action::Type(text) => self.on_page(|page| page.type_text(&text)),
            Action::Key(key) => self.on_page(|page| page.key(key)),
            Action::Reload => {
                self.log.push(Source::Preview, "started again");
                self.start();
            }
            Action::Reset => self.reset(),
            Action::OpenedWith(argument) => {
                self.log.push(Source::Preview, format!("opened with {argument:?}"));
                if let Some(app) = &mut self.app {
                    app.give_argument(argument);
                }
            }
            Action::Shared(offer) => self.share(offer),
            Action::Set(settings) => self.set(settings),
        }
    }

    /// Looks for a new build, or a change of its own files (`ui/`, `i18n/`),
    /// for an update the app asked for, and for the next frame of what moves
    /// on its page: whether any came.
    pub fn tick(&mut self, now: Instant) -> bool {
        if self.watch.changed() {
            self.log.push(Source::Preview, "a new build, or its own files changed: started again");
            self.start();
            return true;
        }
        let pictures = &mut self.calling.pictures;
        let moved = self.app.as_mut().is_some_and(|app| {
            let seen = pictures.go_on(app, now);
            app.move_pictures(now) || seen
        });
        moved
            || self.moves_at.is_some_and(|at| at <= now)
            || self.app.as_ref().is_some_and(|app| app.wants_update(now))
    }

    /// The app updated if it has something to answer, and again as the
    /// pictures it has made for it (a video's first frame, one to be sent)
    /// are there, a link of its to the web tapped said, and its page drawn:
    /// once more after each update for what it is told of as it shows (an
    /// element come in sight).
    pub fn settle(&mut self) {
        let until = Instant::now() + PATIENCE;
        let is_making = |it: &Self| it.app.as_ref().is_some_and(App::is_making);
        loop {
            // Looked at before: what is made meanwhile is still to be shown.
            let made = !is_making(self);
            if self.app.as_ref().is_some_and(|app| app.wants_update(Instant::now())) {
                self.update();
            }
            if (made && !is_making(self)) || Instant::now() > until {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        if let Some(link) = self.app.as_mut().and_then(App::take_link) {
            let said = format!("a link to {link} was tapped (the preview opens no browser)");
            self.log.push(Source::Preview, said);
        }
        self.draw();
        for _ in 0..SHOWINGS {
            if !self.app.as_mut().is_some_and(|app| app.page().0.has_events()) {
                break;
            }
            self.update();
            self.draw();
        }
    }

    /// How long until the next look for a build, or the frame the app
    /// asked for or its page moves in, whichever is first.
    #[must_use]
    pub fn next_wake(&self, now: Instant) -> Duration {
        let frame = self.app.as_ref().and_then(App::next_frame);
        // Nothing says that a picture's frame is drawn: it is looked for.
        let soon = || now + Duration::from_millis(1);
        let app = self.app.as_ref();
        let drawn = app.is_some_and(App::draws_pictures).then(soon);
        let picture = app.and_then(App::pictures_move_at).into_iter().chain(drawn);
        let call = self.calling.pictures.due(now);
        let frame = frame.into_iter().chain(self.moves_at).chain(picture).chain(call).min();
        frame.map_or(WATCH_EVERY, |at| at.saturating_duration_since(now).min(WATCH_EVERY))
    }

    #[must_use]
    pub fn screen(&self) -> &Canvas {
        &self.canvas
    }

    #[must_use]
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    #[must_use]
    pub fn identity(&self) -> &Identity {
        &self.origin.identity
    }

    /// Where on the page a finger was put down or moved to last.
    #[must_use]
    pub fn finger(&self) -> (f32, f32) {
        self.finger
    }

    /// Whether something of the page has the finger put down on it.
    #[must_use]
    pub fn has_finger(&self) -> bool {
        self.drag.has_finger()
    }

    /// Why the app is not running; `None` while it runs.
    #[must_use]
    pub fn failure(&self) -> Option<&str> {
        self.failure.as_deref()
    }

    #[must_use]
    pub fn timing(&self) -> Timing {
        self.timing
    }

    #[must_use]
    pub fn log(&self) -> &Log {
        &self.log
    }

    /// The page's nodes; none while the app is not running.
    pub fn nodes(&mut self) -> Vec<Node> {
        let viewport = self.settings.viewport();
        self.app.as_mut().map_or_else(Vec::new, |app| inspect::nodes(app.page().0, viewport))
    }

    /// The page as text, a node a line.
    pub fn outline(&mut self) -> String {
        let viewport = self.settings.viewport();
        self.app.as_mut().map_or_else(String::new, |app| inspect::outline(app.page().0, viewport))
    }

    /// What the app keeps in its store.
    #[must_use]
    pub fn stored(&self) -> Vec<(String, String)> {
        self.app.as_ref().map_or_else(Vec::new, App::stored)
    }

    /// The shared files' folder.
    fn shared(&self) -> Option<PathBuf> {
        self.origin.files.clone().or_else(|| shared_beside(&self.origin.data))
    }

    fn start(&mut self) {
        self.app = None;
        self.editor = page::Editor::new(Instant::now());
        self.drag = page::Drag::default();
        self.failure = None;
        self.recorder = Recorder::default();
        self.calling = Calling::default();
        self.recorder.hold_still(self.settings.context().fixed_millis.is_some());
        let started = Instant::now();
        let setup = self.setup();
        let app = fs::read(&self.origin.identity.component)
            .map_err(|error| format!("the component cannot be read: {error}"))
            .and_then(|bytes| {
                App::start(&self.engine, &bytes, setup).map_err(|error| error.to_string())
            });
        self.timing = Timing { start: millis_since(started), ..Timing::default() };
        match app {
            Ok(mut app) => {
                app.offer_films(true);
                app.set_phone(self.origin.phone.clone());
                if let Some(store) = &self.origin.store {
                    app.set_store(store.view.clone());
                    // What its first page reads of the store comes with
                    // its first update.
                    app.refresh();
                }
                if let Some(argument) = &self.origin.opened_with {
                    app.give_argument(argument.clone());
                }
                if self.origin.shared_with != Offer::default() {
                    let to = (&self.origin.manifest, &*self.origin.data);
                    let said = sharing::give(&mut app, &self.origin.shared_with, to, true);
                    self.log.push(Source::Preview, said);
                }
                self.begin_media(&mut app);
                self.app = Some(app);
                self.log.push(Source::Preview, format!("started in {:.0} ms", self.timing.start));
                self.update();
            }
            Err(error) => self.stop(error),
        }
    }

    /// What the app is started with: the phone the preview is for it.
    fn setup(&self) -> Setup {
        let mut context = self.settings.context();
        if let Some(system) = &self.origin.system {
            let System { dark, language, .. } = context.system;
            context.system = System { dark, language, ..system.clone() };
        }
        Setup {
            data: self.origin.data.clone(),
            context,
            needs: self.origin.manifest.needs.clone(),
            alarm: AlarmState::default(),
            woken: false,
            // A developer's app may reach their own machine; an answer
            // comes at the next look for a build.
            network: match &self.origin.canned {
                Some(canned) => Network::canned(canned.clone()),
                None => Network::new(&[], true, Arc::new(|| {})),
            },
            origins: self.origin.manifest.network.clone(),
            shared: self.shared(),
            films: Some(Arc::new(films::open)),
            // A computer has no phone's camera, but a picture may stand in.
            cameras: self.origin.camera.as_ref().map_or_else(Cameras::default, |_| Camera::ALL),
            microphone: true,
            own_files: self.origin.folder.clone(),
            // Its page is a browser's, which shows no picker of its own.
            picker: self.origin.offers,
            wallpaper: self.origin.offers,
            secrecy: self.origin.offers,
        }
    }

    /// Its sound, its video and its camera as an app begun finds them.
    fn begin_media(&mut self, app: &mut App) {
        self.media = Media::default();
        self.media.begin(app);
        if let Some(camera) = &mut self.origin.camera {
            camera.begin();
        }
    }

    fn reset(&mut self) {
        // What it set is on the disk first, not written after it is emptied.
        apphost::flush_stores();
        match fs::remove_dir_all(&self.origin.data) {
            Ok(()) => self.log.push(Source::Preview, "its store emptied"),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => self.log.push(Source::Preview, format!("its store stays: {error}")),
        }
        self.start();
    }

    /// `offer`, or something invented, shared with the app by another.
    fn share(&mut self, offer: Option<Offer>) {
        let manifest = &self.origin.manifest;
        let invented = || sharing::invented(manifest, &std::env::temp_dir());
        let said = match (offer.map_or_else(invented, Ok), &mut self.app) {
            (Ok(offer), Some(app)) => {
                sharing::give(app, &offer, (manifest, &self.origin.data), false)
            }
            (Err(why), _) => format!("nothing is shared with the app: {why}"),
            (_, None) => return,
        };
        self.log.push(Source::Preview, said);
    }

    fn set(&mut self, settings: Settings) {
        let restart = self.settings.restarts_for(&settings);
        if settings.screen() != self.settings.screen() {
            let (width, height) = settings.screen();
            self.canvas = Canvas::new(width, height);
        }
        self.fonts.set_text_scale(settings.text_scale());
        self.settings = settings;
        if restart {
            self.log.push(Source::Preview, "started again for its language, clock or text size");
            self.start();
        }
    }

    fn back(&mut self) {
        let Some(app) = &mut self.app else {
            return;
        };
        if !page::back(app.page().0) {
            self.log.push(Source::Preview, "Back: the page does not listen for it");
        }
    }

    fn on_page(&mut self, act: impl FnOnce(&mut OnPage<'_>)) {
        let viewport = self.settings.viewport();
        self.acted = Instant::now();
        if let Some(app) = &mut self.app {
            let editor = (&mut self.editor, self.acted);
            let (fonts, drag) = (&mut self.fonts, &mut self.drag);
            act(&mut OnPage { app, fonts, viewport, drag, editor });
        }
    }

    fn update(&mut self) {
        let shared = self.shared();
        let Some(app) = &mut self.app else {
            return;
        };
        let started = Instant::now();
        self.recorder.tell(app);
        let result = app.update();
        self.timing.update = millis_since(started);
        self.timing.updates += 1;
        for line in app.take_logs() {
            self.log.push(Source::App, line);
        }
        let now = self.settings.context().fixed_millis.unwrap_or_else(now_millis);
        answer_phone(app, &mut self.origin.phone, (&mut self.log, now));
        self.recorder.answer(app, self.origin.camera.as_ref().map(Camera::file), &mut self.log);
        self.calling.answer(app, &mut self.log);
        handed_over(app, &mut self.log);
        for notice in app.take_notices() {
            self.log.push(Source::App, said(&notice));
        }
        if let Some(glance) = app.take_glance() {
            self.log.push(Source::App, at_a_glance(glance));
        }
        answer_store(app, self.origin.store.as_mut(), &mut self.log);
        let seen = (&mut self.media, self.origin.camera.as_mut(), shared.as_deref());
        answer_media(app, seen, &mut self.log);
        if let Some(system) = app.take_system_change() {
            // A Settings app's theme is the preview's, as it is the phone's.
            self.settings.dark = system.dark;
            self.log.push(Source::App, format!("system: {system:?}"));
        }
        asked_of_the_clock(app, &mut self.log);
        asked_of_the_system(app, &mut self.log);
        asked_of_the_pad(app, &mut self.log);
        if let Err(error) = result {
            self.stop(error.to_string());
        }
    }

    fn stop(&mut self, error: String) {
        self.log.push(Source::Preview, error.clone());
        self.app = None;
        self.failure = Some(error);
    }

    fn draw(&mut self) {
        let started = Instant::now();
        self.moves_at = None;
        let ground = if self.settings.dark { DARK_BASE } else { LIGHT_BASE };
        if let Some(app) = &mut self.app {
            let (document, images) = app.page();
            // As it was when the person last did anything, the caret shows
            // and does not blink; and not at all where time stands still.
            let editor = (&mut self.editor, self.acted);
            let shown = !self.settings.fixed_time;
            if !shown {
                editor.0.follow(document, editor.1);
                editor.0.tell(document);
            }
            let parts = (&mut self.canvas, &mut self.fonts, images);
            let editor = shown.then_some(editor);
            // Where time stands still, what moves has.
            self.moves.tell(document, started, shown.then_some(1.0));
            self.drawn.draw(document, self.settings.viewport(), parts, editor, ground);
            self.moves_at = self.moves.next(document).map(|at| at.max(started + FRAME));
            app.saw_pictures(self.drawn.pictures());
        } else {
            self.canvas.clear(ground);
        }
        self.timing.draw = millis_since(started);
    }
}

/// What `app` has for another, opened or asked about by the phone: said.
fn handed_over(app: &mut App, log: &mut Log) {
    if let Some(source) = app.take_open_request() {
        let with = app.take_open_argument().map(|argument| format!(" with {argument:?}"));
        let with = with.unwrap_or_default();
        log.push(Source::Preview, format!("the app asked to open {source}{with}"));
    }
    if let Some(offer) = app.take_share() {
        let shared = format!("shared: {} (the phone asks with whom)", sharing::said(&offer));
        log.push(Source::App, shared);
    }
}

/// What `app` asked of the phone's system, which the preview has not: said.
fn asked_of_the_system(app: &mut App, log: &mut Log) {
    if let Some(kind) = app.take_screen_lock_request() {
        let asked = format!("system: the phone's pad asked for a screen lock: {kind:?}");
        log.push(Source::App, asked);
    }
    for ask in app.take_system_asks() {
        log.push(Source::App, format!("system: {ask:?}"));
    }
}

/// What `app` asked of the phone's store, done in the preview's own.
fn answer_store(app: &mut App, store: Option<&mut Store>, log: &mut Log) {
    let asks = app.take_store_asks();
    let Some(store) = store.filter(|_| !asks.is_empty()) else {
        return;
    };
    for ask in asks {
        if let Some((asked, picture)) = store.answer(&ask) {
            app.give_store_picture(&asked, picture);
        } else {
            log.push(Source::App, format!("store: {ask:?}"));
        }
    }
    app.set_store(store.view.clone());
    app.refresh();
}

/// What `app` asked of its sound, its video, its camera and what the phone
/// offers it, done as the preview does it, and logged.
fn answer_media(
    app: &mut App,
    (media, camera, shared): (&mut Media, Option<&mut Camera>, Option<&Path>),
    log: &mut Log,
) {
    let mut told = media.answer(app);
    if let Some(camera) = camera {
        told.extend(camera.answer(app, shared));
    }
    told.extend(refuse_offers(app));
    for line in told {
        log.push(Source::App, line);
    }
}

/// What `app` asked of the phone's pickers and its wallpaper, a line for
/// each: its pickers are closed at once with nothing picked.
fn refuse_offers(app: &mut App) -> Vec<String> {
    let asks = app.take_pick_asks();
    let mut told = Vec::new();
    for ask in &asks {
        told.push(format!("picker {} opened (the preview picks nothing)", ask.id()));
        app.answer_pick(ask.id(), Picked::Cancelled);
    }
    if let Some(picture) = app.take_wallpaper_offer() {
        told.push(format!("wallpaper: {} offered", picture.display()));
    }
    told
}

/// The app's page, to act on.
struct OnPage<'a> {
    app: &'a mut App,
    fonts: &'a mut Fonts,
    viewport: page::Viewport,
    drag: &'a mut page::Drag,
    /// The caret of the field in focus, and the time it is moved at.
    editor: (&'a mut page::Editor, Instant),
}

impl OnPage<'_> {
    /// A finger put down and lifted: a tap, but for what has the finger.
    fn tap(&mut self, at: (f32, f32)) {
        self.press(at);
        if self.drag.has_finger() {
            self.release();
        } else {
            let document = self.app.page().0;
            page::tap(document, self.viewport, self.fonts, at);
            let (editor, now) = &mut self.editor;
            editor.tap((document, self.viewport, self.fonts), at, 1, *now);
        }
    }

    /// Held on what listens for no hold, a finger taps as it is lifted; on a
    /// field's text, it selects the word there.
    fn hold(&mut self, at: (f32, f32)) {
        let document = self.app.page().0;
        let held = page::hold(document, self.viewport, self.fonts, at);
        let (editor, now) = &mut self.editor;
        if !held && !editor.tap((document, self.viewport, self.fonts), at, 2, *now) {
            self.tap(at);
        }
    }

    fn press(&mut self, at: (f32, f32)) {
        self.drag.put(self.app.page().0, self.viewport, self.fonts, at);
    }

    fn release(&mut self) {
        self.drag.released(self.app.page().0);
    }

    /// The two fingers one above the other, turned a little at a time, as
    /// fingers do.
    fn pinch(&mut self, (x, y): (f32, f32), scale: f32, turn: f32) {
        let steps = (turn.abs() / TURNED_AT_ONCE).ceil().max(1.0) as u16;
        for step in 0..=steps {
            let done = f32::from(step) / f32::from(steps);
            let (across, down) = (turn * done).to_radians().sin_cos();
            let far = FINGERS_APART / 2.0 * (1.0 + (scale - 1.0) * done);
            let (across, down) = (across * far, down * far);
            let fingers = [(x + across, y - down), (x - across, y + down)];
            if !self.drag.pinched(self.app.page().0, self.viewport, self.fonts, fingers) {
                return;
            }
        }
        self.release();
    }

    fn scroll(&mut self, at: (f32, f32), by: (f32, f32)) {
        page::scroll_at(self.app.page().0, self.viewport, at, by);
    }

    fn drag(&mut self, at: (f32, f32), by: (f32, f32)) {
        self.drag.moved(self.app.page().0, self.viewport, self.fonts, at, by);
    }

    fn type_text(&mut self, text: &str) {
        self.edit(page::Action::Insert(text.to_owned()));
    }

    fn edit(&mut self, action: page::Action) {
        let (editor, now) = &mut self.editor;
        editor.act(self.app.page().0, self.fonts, action, *now);
    }

    fn key(&mut self, key: Key) {
        self.edit(match key {
            Key::Backspace => page::Action::Erase(page::Erase::Back),
            Key::Enter => page::Action::Enter,
            Key::Go { to, select } => page::Action::Move { to, select },
        });
    }
}

/// What `app` asked of the phone done in `phone`, and logged; the app then
/// sees so at its next update, now.
fn answer_phone(app: &mut App, phone: &mut PhoneView, (log, now): (&mut Log, i64)) {
    let asked = app.take_phone_asks();
    if asked.is_empty() {
        return;
    }
    for ask in asked {
        log.push(Source::App, crate::phone::answer(phone, ask, now));
    }
    app.set_phone(phone.clone());
    app.refresh();
}

/// The screen lock an app asked the phone's own pad for, said: a computer
/// has no such pad.
fn asked_of_the_pad(app: &mut App, log: &mut Log) {
    if let Some(kind) = app.take_screen_lock_request() {
        let asked = format!("system: the phone's pad asked for a screen lock: {kind:?}");
        log.push(Source::App, asked);
    }
}

/// What the app asked of the clock: to be woken in the background, an alarm.
fn asked_of_the_clock(app: &mut App, log: &mut Log) {
    if let Some(at) = app.take_wake_request() {
        log.push(Source::App, format!("background: wake at {at} (the preview wakes nothing)"));
    }
    if let Some(until) = app.take_hush() {
        log.push(Source::App, format!("quiet: until {until} (the preview quiets nothing)"));
    }
    for request in app.take_alarm_requests() {
        log.push(Source::App, format!("alarm: {request:?} (the preview rings nothing)"));
    }
}

/// What an app says at a glance, for the log: the phone would have it in a
/// widget.
fn at_a_glance(glance: GlanceAsk) -> String {
    let GlanceAsk::Show(glance) = glance else {
        return "glance: none".to_owned();
    };
    let Glance { title, value, detail, progress, lines } = glance;
    let progress = progress.map(|percent| format!(" · {percent} %")).unwrap_or_default();
    let lines = lines.iter().map(|line| format!(" · {} {}", line.at, line.text));
    format!("glance: {title} · {value} · {detail}{progress}{}", lines.collect::<String>())
}

/// A notification posted or cancelled, as the log says it.
fn said(notice: &Notice) -> String {
    match notice {
        Notice::Post { id, title, text, opens } => {
            let opens = opens.as_ref().map(|opens| format!(" (opens {opens})"));
            format!("notification {id}: {title}: {text}{}", opens.unwrap_or_default())
        }
        Notice::Cancel { id } => format!("notification {id} cancelled"),
    }
}

/// Now, as now-millis counts: milliseconds since 1970.
fn now_millis() -> i64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.map_or(0, |since| i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
}

fn millis_since(started: Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1000.0
}

/// The shared files the app reaches: beside its own data, for every app
/// the preview opens, with the folders a phone has.
fn shared_beside(data: &Path) -> Option<PathBuf> {
    let shared = data.parent()?.join("shared");
    for folder in apphost::SHARED_FOLDERS {
        fs::create_dir_all(shared.join(folder)).ok()?;
    }
    Some(shared)
}
