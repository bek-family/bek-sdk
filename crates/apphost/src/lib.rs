//! The host apps run in: each app a WebAssembly component of the phone's
//! world, run by wasmtime in a sandbox of its own, given only the
//! interfaces of `wit/` and bounded in time and memory.

mod bindings;
mod bluetooth;
mod calls;
mod camera;
mod clipboard;
mod codes;
mod contacts;
mod dom;
mod edit;
mod emergency;
mod family;
mod files;
mod filming;
mod films;
mod glance;
mod host_api;
mod launch;
mod media;
mod messages;
mod moving;
mod net;
mod newer;
mod own;
mod phone;
mod pick;
mod preview;
mod private;
mod radio;
mod recorder;
mod rtc;
mod secrecy;
mod share;
mod socket;
mod state;
mod storage;
mod store;
mod store_index;
mod system;
mod transfer;
mod vpn;
mod wallpaper;
mod web;
mod words;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use page::Images;
use page::dom::Document;
use render::Bitmap;
use wasmtime::component::{Component, HasSelf, Linker};
use wasmtime::{Cache, CacheConfig, Config, Store, StoreLimitsBuilder, UpdateDeadline};

pub use bluetooth::{
    BluetoothAsk, BluetoothDevice, BluetoothKind, BluetoothState, BluetoothWhy, Devices,
};
pub use calls::{CallRecord, PhoneAsk, PhoneView, VideoStanding};
pub use camera::{CameraAsk, Cameras, PLAIN, Sight, Spot, WIDE};
pub use clipboard::{Copied, MAX_COPIED};
pub use codes::code_in;
pub use contacts::{ContactRecord, Kin, ParentRecord, Picture};
pub use emergency::{BLOOD_TYPES, EMERGENCY_CONTACTS, EmergencyContact, Medical};
pub use family::{
    AppLimit, Family, FamilyAsk, Focus, Household, Limits, PARENTS, Parent, SLEEP_SOUNDS,
    SleepHours, Wish, WishAnswer,
};
pub use files::FOLDERS as SHARED_FOLDERS;
pub use filming::{FilmAsk, Filming, Made, Making};
pub use films::{Film, OpenFilm, open_film};
pub use glance::{Glance, GlanceAsk, GlanceLine};
pub use media::{AudioAsk, AudioView, Skip, VideoAsk, VideoClock};
pub use messages::{MessageProgress, MessageRecord, MessageTrouble};
pub use net::{Canned, MAX_BODY, MAX_IN_FLIGHT, Network, origin_of};
pub use newer::{NewerSystem, UpdateNews, UpdateStage};
pub use package::Manifest;
pub use pick::{MAX_PICKED, PickAsk, Picked, copy_into};
pub use private::{own_folder, own_path};
pub use radio::{WifiDoing, WifiTrouble};
pub use recorder::{RecorderAsk, Recording};
pub use rtc::{
    CallAgreed, CallAsked, CallCarrier, CallCoding, CallFrame, CallPicture, CallPose, FRAME,
    MAX_LINES, RINGS_FOR, Ring, VOICE_RATE, Voice,
};
pub use share::{Given, Offer, Offered, kind_of, share_into, small_picture};
pub use state::{
    AlarmAnswer, AlarmManner, AlarmRequest, AlarmState, CatalogEntry, Context, Notice,
};
pub use storage::flush as flush_stores;
pub use store::{
    Activity, Banner, DeviceKind, Listed, Shelf, Stage, StoreAsk, StoreJob, StorePage,
    StorePicture, StoreShown, StoreView,
};
pub use system::PhoneLook;
pub use system::{ACTION_TIMES, FLASH_COLOURS, VOLUME_SHORTCUTS};
pub use system::{ALARM_TONES, LockKind, NOTIFICATION_TONES, RINGTONES, ToneKind};
pub use system::{
    AUTHS, AccessPoint, BUTTON_HOLDS, CALL_FILTERS, COLOUR_SCHEMES, COLOUR_TEMPERATURES,
    CORRECTION_MODES, DISPLAY_SIZES, DataUsage, HOME_LAYOUTS, HOME_SWIPES_DOWN, HOME_SWIPES_UP,
    LOCK_NOTIFICATIONS, LOCK_SHORTCUTS, NAVIGATIONS, NETWORK_MODES, NFC_REMINDERS, POWER_TWICE,
    QUIET_CALLS, RECENTS_LAYOUTS, TEXT_SIZES, WifiDetails, WifiSaved,
};
pub use system::{
    AnimationSpeed, AppInfo, BATTERY_STYLES, Battery, BatteryHealth, Charger, Charging, DefaultApp,
    FoundNetwork, HOLD_DELAYS, HOTSPOT_BANDS, HOTSPOT_LIMIT_DOES, Hotspot, HotspotSetup,
    JoinedDevice, KEYBOARDS, LocalTime, MEMORY_EXTENSIONS, MemoryUse, MobileNetwork, NetworkChoice,
    Options, Power, SCREEN_TIMEOUTS, StorageUse, Stored, Switch, Switches, System, SystemAsk,
    Tethering, VolteStanding, Wakers, Wellbeing, WifiNetwork,
};
pub use system::{AppBatteryUsage, AppDataUsage};
pub use system::{Certificate, Certificates, DnsMode, DnsStanding, PrivateDns};
pub use vpn::{Vpn, VpnAsk, VpnStanding, VpnText, Vpns};
pub use wallpaper::{LookPicture, Looks};
pub use wasmtime::Engine;
pub use web::{DownloadState, Look, WebAsk, WebDownload, WebTab};

use crate::bindings::PhoneApp;
use crate::net::Fetches;
use crate::own::OwnFiles;
use crate::private::Private;
use crate::state::AppState;
use crate::storage::Storage;

/// How often the engine's epoch advances: the precision of the time limits.
const EPOCH_TICK: Duration = Duration::from_millis(10);
/// How long instantiation and `init` may run, in ticks: about ten seconds.
const START_TICKS: u64 = 1000;
/// How long one `update` may run, in ticks: about a second. An app still in
/// `update` after that is not slow but stuck.
const UPDATE_TICKS: u64 = 100;
/// The most linear memory one app may hold: 256 MiB.
const MAX_MEMORY: usize = 256 << 20;

/// Why an app could not run.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("the engine cannot be made: {0}")]
    Engine(String),
    #[error("the component cannot be compiled: {0}")]
    Compile(String),
    #[error("the app did not start: {0}")]
    Start(String),
    #[error("the app stopped: {0}")]
    Stopped(String),
}

/// The engine every app is compiled by, with epoch interruption on and its
/// clock ticking; what it compiles kept in `cache`, when given, so that an
/// app compiled once (as it is installed) opens at once from then on.
/// wasmtime keeps it, read back whole and checked, never mapped from the
/// file: the folder may be one no program runs from.
///
/// # Errors
///
/// When wasmtime cannot set itself up on this machine, or its cache in
/// `cache`.
pub fn engine(cache: Option<&Path>) -> Result<Engine, AppError> {
    let mut config = Config::new();
    config.epoch_interruption(true);
    if let Some(folder) = cache {
        let mut kept = CacheConfig::new();
        kept.with_directory(folder);
        let cache = Cache::new(kept).map_err(|error| AppError::Engine(error.to_string()))?;
        config.cache(Some(cache));
    }
    let engine = Engine::new(&config).map_err(|error| AppError::Engine(error.to_string()))?;
    let ticking = engine.clone();
    std::thread::Builder::new()
        .name("epoch".to_owned())
        .spawn(move || {
            loop {
                std::thread::sleep(EPOCH_TICK);
                ticking.increment_epoch();
            }
        })
        .map_err(|error| AppError::Engine(error.to_string()))?;
    Ok(engine)
}

/// `component` compiled by `engine`, as an app is when it starts: kept in
/// the engine's cache, if it has one, for the app to start at once.
///
/// # Errors
///
/// When it is not a component the engine can compile.
pub fn compile(engine: &Engine, component: &[u8]) -> Result<(), AppError> {
    Component::from_binary(engine, component)
        .map(drop)
        .map_err(|error| AppError::Compile(error.to_string()))
}

/// What an app is started with.
#[allow(clippy::struct_excessive_bools, reason = "each is there or not")]
pub struct Setup {
    /// The folder its own store is kept in, when its manifest needs
    /// `storage`; else the store is in memory.
    pub data: PathBuf,
    pub context: Context,
    /// What its manifest says it may do more than draw: `notify`, …
    pub needs: Vec<String>,
    /// Its alarm as the phone keeps it, for its `alarm` to read.
    pub alarm: AlarmState,
    /// Whether it is started as a wake it asked for (`background`): its
    /// `init` then reads `woken` as true.
    pub woken: bool,
    /// The network its `fetch` reaches, and the origins its manifest lists
    /// under `network`, the only ones it may reach.
    pub network: Network,
    pub origins: Vec<String>,
    /// The phone's shared files, for an app whose manifest needs `files`;
    /// none when the phone has none to give.
    pub shared: Option<PathBuf>,
    /// What opens a video other than the camera's AVIs, for its first frame;
    /// none where the device decodes no others.
    pub films: Option<OpenFilm>,
    /// The phone's cameras, for an app whose manifest needs `camera`.
    pub cameras: Cameras,
    /// Whether the phone has a microphone, for an app whose manifest needs
    /// `microphone` (`recorder`).
    pub microphone: bool,
    /// The folder its own files (`ui/`, `i18n/`) are read from, as they
    /// are now: the preview's; else they are its package's.
    pub own_files: Option<PathBuf>,
    /// Whether the device shows a picker of files for its `pick`
    /// ([`App::take_pick_asks`]); without one, its pickers do not open.
    pub picker: bool,
    /// Whether the device has a wallpaper its `wallpaper` offers pictures
    /// for ([`App::take_wallpaper_offer`]).
    pub wallpaper: bool,
    /// Whether the device leaves a page its app hides (`secrecy`,
    /// [`App::hides`]) out of its pictures of the screen.
    pub secrecy: bool,
}

/// An app, running.
pub struct App {
    store: Store<AppState>,
    world: PhoneApp,
}

impl App {
    /// Compiles `component`, instantiates it and runs its `init`.
    ///
    /// # Errors
    ///
    /// When it is not a component of the phone's world, or traps, or
    /// overspends its time or memory while starting.
    pub fn start(engine: &Engine, component: &[u8], setup: Setup) -> Result<Self, AppError> {
        let own = match setup.own_files {
            Some(folder) => OwnFiles::Folder(folder),
            None => {
                OwnFiles::Packed(package::resources::of_component(component).unwrap_or_default())
            }
        };
        let component = Component::from_binary(engine, component)
            .map_err(|error| AppError::Compile(error.to_string()))?;
        let linker = linker(engine).map_err(|error| AppError::Compile(error.to_string()))?;
        let limits = StoreLimitsBuilder::new().memory_size(MAX_MEMORY).build();
        let keeps = setup.needs.iter().any(|need| need == "storage");
        let private = if keeps { Private::new(&setup.data) } else { Private::default() };
        let storage = Storage::new(setup.data, keeps);
        let links = setup.needs.iter().any(|need| need == "links");
        let fetches = Fetches::new(setup.network, &setup.origins).with_links(links);
        let mut state = AppState::new(storage, fetches, setup.context, setup.needs, limits);
        (state.alarm, state.woken) = (setup.alarm, setup.woken);
        state.shared = files::Shared::new(setup.shared);
        (state.shared.private, state.shared.films.open) = (private, setup.films);
        state.camera.cameras = setup.cameras;
        state.recorder.offered = setup.microphone;
        state.own = own;
        state.picks.offered = setup.picker;
        state.wallpaper.offered = setup.wallpaper;
        state.secrecy = secrecy::Secrecy::begun(setup.secrecy);
        let mut store = Store::new(engine, state);
        store.limiter(|state| &mut state.limits);
        // Before instantiation too: a component may run code while it is
        // instantiated, and without a deadline it would trap at once.
        store.set_epoch_deadline(START_TICKS);
        store.epoch_deadline_callback(|mut store| {
            Ok(past_its_time(std::mem::take(&mut store.data_mut().shared.spent)))
        });
        let world = PhoneApp::instantiate(&mut store, &component, &linker)
            .and_then(|world| world.call_init(&mut store).map(|()| world))
            .map_err(|error| AppError::Start(format!("{error:#}")))?;
        store.data_mut().woken = false;
        Ok(Self { store, world })
    }

    /// Runs the app's `update`: it answers its page's events and draws.
    ///
    /// # Errors
    ///
    /// When it traps or runs past its time.
    pub fn update(&mut self) -> Result<(), AppError> {
        self.store.data_mut().requests.frame_at = None;
        self.store.data().fetches.take_arrived();
        self.store.data().transfers.take_moved();
        let answering = self.store.data().document.has_events();
        self.store.data_mut().answering = answering;
        self.store.data_mut().shared.spent = Duration::ZERO;
        self.store.set_epoch_deadline(UPDATE_TICKS);
        self.world
            .call_update(&mut self.store)
            .map_err(|error| AppError::Stopped(format!("{error:#}")))
    }

    /// Whether the app should update now: something happened on its page,
    /// the frame it asked for is due, an answer to its `fetch`, a message
    /// on its `socket` or word of its line (`rtc`) came, or its `transfer`
    /// went on.
    #[must_use]
    pub fn wants_update(&self, now: Instant) -> bool {
        let state = self.store.data();
        state.document.has_events()
            || state.requests.frame_at.is_some_and(|at| at <= now)
            || state.fetches.arrived()
            || state.transfers.moved()
    }

    /// The device slept `missed` that the monotonic clock did not count: the
    /// frame the app asked for is due that much sooner.
    pub fn slept(&mut self, missed: Duration) {
        let due = &mut self.store.data_mut().requests.frame_at;
        *due = due.map(|at| at.checked_sub(missed).unwrap_or(at));
    }

    /// Whether it has a connection kept open (`socket`): one that needs
    /// `background` is then run off the screen too as something comes.
    #[must_use]
    pub fn is_connected(&self) -> bool {
        self.store.data().sockets.any()
    }

    /// Whether it has a line to another device open (`rtc`), the voices on
    /// it or not yet: it is run off the screen too as something comes, and
    /// the device is kept awake.
    #[must_use]
    pub fn is_calling(&self) -> bool {
        self.store.data().lines.any()
    }

    /// The voices of its line, for the embedder to give the microphone to
    /// and play, while the two are connected.
    #[must_use]
    pub fn voice(&self) -> Option<Voice> {
        self.store.data().lines.voice()
    }

    /// Who calls the person by it, while it rings.
    #[must_use]
    pub fn ringing(&self) -> Option<&Ring> {
        self.store.data().lines.ringing(Instant::now())
    }

    /// The person answered who it rings for, or did not: it rings no more,
    /// and an update is asked for, for it to hear.
    pub fn choose(&mut self, answered: bool) {
        self.store.data_mut().lines.choose(answered);
        self.refresh();
    }

    /// Its lines hung up by the person on the device's own screen: the app
    /// hears that they chose so, and that the lines are closed.
    pub fn hang_up(&mut self) {
        self.store.data_mut().lines.hang_up();
    }

    /// Started off the screen, it is what the person sees from now on: the
    /// device's `cameras` and its `microphone` are there for it.
    pub fn come_forward(&mut self, cameras: Cameras, microphone: bool) {
        let state = self.store.data_mut();
        (state.camera.cameras, state.recorder.offered) = (cameras, microphone);
        self.refresh();
    }

    /// Whether it waits for an answer to a request of its own (`fetch`,
    /// `transfer`), for a connection to open (`socket`), or for a picture it
    /// has written.
    #[must_use]
    pub fn is_asking(&self) -> bool {
        let state = self.store.data();
        let network = state.fetches.any() || state.transfers.any() || state.sockets.opening();
        network || self.is_making()
    }

    /// Whether a picture is being made for it on another thread: one it has
    /// written, or a video's first frame. It wants an update once that is
    /// done.
    #[must_use]
    pub fn is_making(&self) -> bool {
        self.store.data().fetches.is_making()
    }

    /// Whether something came of its requests or its connections since it
    /// last ran.
    #[must_use]
    pub fn has_heard(&self) -> bool {
        self.store.data().fetches.arrived()
    }

    /// When the frame it asked for is due, if it asked for one.
    #[must_use]
    pub fn next_frame(&self) -> Option<Instant> {
        self.store.data().requests.frame_at
    }

    /// Its page, to lay out, draw and pass touches to, and its pictures.
    pub fn page(&mut self) -> (&mut Document, &Images) {
        let state = self.store.data_mut();
        (&mut state.document, &state.images)
    }

    /// Which of its pictures are seen, by their numbers, as its page was
    /// last drawn ([`page::Drawn::pictures`]): those that move (`moving`) go
    /// on while they are.
    pub fn saw_pictures(&mut self, seen: Vec<u32>) {
        self.store.data_mut().moves.seen = seen;
    }

    /// Whether a frame of one of them is drawn, to be taken by
    /// [`App::move_pictures`]: the embedder is woken as it is, as for an
    /// answer.
    #[must_use]
    pub fn pictures_moved(&self) -> bool {
        self.store.data().moves.moved()
    }

    /// Its pictures that move moved on: the frames drawn since put in their
    /// places, and those due by `now` of the ones seen asked for. Whether
    /// its page is to be drawn again. For an app that is on the screen: of
    /// one nobody asks this of, nothing is drawn.
    pub fn move_pictures(&mut self, now: Instant) -> bool {
        let state = self.store.data_mut();
        state.moves.go_on(&mut state.images, now)
    }

    /// Whether a frame asked for is not drawn yet, for an embedder that is
    /// not woken as one is.
    #[must_use]
    pub fn draws_pictures(&self) -> bool {
        self.store.data().moves.draws()
    }

    /// When the next frame of one is due, to be asked for then; none while
    /// none is seen.
    #[must_use]
    pub fn pictures_move_at(&self) -> Option<Instant> {
        self.store.data().moves.due()
    }

    /// What it sees through the phone's camera: for a call with pictures,
    /// while the camera is on for it; or else once it asked for a view.
    #[must_use]
    pub fn camera_view(&self) -> Option<Sight> {
        let state = self.store.data();
        state.lines.sight().or_else(|| state.camera.view.map(|_| state.camera.sight))
    }

    /// Whether the photos and videos it takes say where they were taken.
    #[must_use]
    pub fn camera_places(&self) -> bool {
        self.store.data().camera.places
    }

    /// Whether it asked to know where the phone is, for itself (`location`) or
    /// its photos: an app that may, and did not ask yet, needs nothing found.
    #[must_use]
    pub fn seeks_place(&self) -> bool {
        let state = self.store.data();
        state.requests.place && state.may("location")
    }

    /// The pictures of its call, for the embedder to send what the camera
    /// sees by, and to show what comes, each through its codec; none of a
    /// call by voice alone.
    #[must_use]
    pub fn picture(&self) -> Option<CallPicture> {
        self.store.data().lines.picture()
    }

    /// Whether its page shows what the other of its call does, as last
    /// drawn, or waits for the first of it: else it need not be decoded.
    #[must_use]
    pub fn sees_other(&self) -> bool {
        let state = self.store.data();
        let seen = &state.moves.seen;
        state.lines.pictured().is_some_and(|line| state.lines.views.sees_other(line, seen))
    }

    /// What the other of its call shows now, opaque, put in its place;
    /// whether it is the first of that call's, for which an update is asked
    /// for. Of a call that is over nothing is shown.
    pub fn put_other_frame(&mut self, width: u32, height: u32, rgba: Vec<u8>) -> bool {
        let state = self.store.data_mut();
        let (Some(line), Some(frame)) =
            (state.lines.pictured(), Bitmap::from_premultiplied(width, height, rgba))
        else {
            return false;
        };
        let first = state.lines.views.put_other(&mut state.images, line, frame);
        if first {
            self.refresh();
        }
        first
    }

    /// What its camera sees now, put in its view's place: `rgba`, `width`
    /// by `height`. Whether it shows a view.
    pub fn put_camera_frame(&mut self, width: u32, height: u32, rgba: Vec<u8>) -> bool {
        let state = self.store.data_mut();
        if state.lines.sight().is_some() {
            let frame = Bitmap::from_premultiplied(width, height, rgba);
            return frame.is_some_and(|it| state.lines.views.put_own(&mut state.images, it));
        }
        let (Some(view), Some(frame)) = (state.camera.view, Bitmap::from_rgba(width, height, rgba))
        else {
            return false;
        };
        state.images.replace(view, frame)
    }

    /// What its camera sees shown by the device itself under its page, in
    /// frames so large, from now until one is put in its view: that is left
    /// clear for them ([`Bitmap::through`]). Whether it was not so before; none
    /// of an app that shows no camera.
    pub fn let_camera_through(&mut self, (width, height): (u32, u32)) -> bool {
        let state = self.store.data_mut();
        let Some(view) = state.camera.view.filter(|_| state.lines.sight().is_none()) else {
            return false;
        };
        let is_so = |it: &Bitmap| it.is_through() && (it.width(), it.height()) == (width, height);
        if state.images.get(view).is_some_and(is_so) {
            return false;
        }
        let through = Bitmap::through(width, height);
        through.is_some_and(|through| state.images.replace(view, through))
    }

    /// The pictures its page shows.
    #[must_use]
    pub fn images(&self) -> &Images {
        &self.store.data().images
    }

    /// The picture its camera's view is on its page, if it shows one.
    #[must_use]
    pub fn camera_picture(&self) -> Option<u32> {
        let state = self.store.data();
        state.camera.view.filter(|_| state.lines.sight().is_none())
    }

    /// The pixels of a photo of what its camera sees now, across and down,
    /// for its `photo-size` to say.
    pub fn set_photo_size(&mut self, size: (u32, u32)) {
        self.store.data_mut().camera.photo = Some(size);
    }

    /// The pixels of a video of what its camera sees now, across and down,
    /// for its `video-size` to say; none said, that is its view's.
    pub fn set_video_size(&mut self, size: Option<(u32, u32)>) {
        self.store.data_mut().camera.video = size;
    }

    /// How many frames a second such a video has, for its `video-rate` to
    /// say, or that it is not known.
    pub fn set_video_rate(&mut self, rate: Option<u32>) {
        self.store.data_mut().camera.rate = rate;
    }

    /// The room of the disk its shared files are on said to be `total`
    /// bytes, `free` of them, whatever it is: in a preview, whose computer's
    /// is no phone's.
    pub fn set_room(&mut self, total: u64, free: u64) {
        self.store.data_mut().shared.room = Some((total, free));
    }

    /// How loud what its video hears is, from 0 to 100, or that nothing
    /// hears, for its `loudness` to say.
    pub fn set_loudness(&mut self, loudness: Option<u32>) {
        self.store.data_mut().camera.loudness = loudness.map(|loud| loud.min(100));
    }

    /// What it asked of the camera since it was last asked, in order.
    pub fn take_camera_asks(&mut self) -> Vec<CameraAsk> {
        std::mem::take(&mut self.store.data_mut().requests.camera)
    }

    /// Its last photo's name in the shared Pictures folder, or its last
    /// video's in Movies, as the phone kept it, for its `last` to say.
    pub fn set_camera_last(&mut self, name: String) {
        self.store.data_mut().camera.last = Some(name);
    }

    /// Its video's recording ended by the phone: the camera stopped, or
    /// the app was left.
    pub fn stop_recording(&mut self) {
        self.store.data_mut().camera.recording = false;
    }

    /// Whether it has the codes in its camera's view read.
    #[must_use]
    pub fn reads_codes(&self) -> bool {
        self.store.data().camera.codes
    }

    /// What the code in its camera's view says, or that there is none, for
    /// its `code`; an update asked for when that is new, for it to see.
    pub fn give_code(&mut self, code: Option<String>) {
        let camera = &mut self.store.data_mut().camera;
        if camera.codes && camera.code != code {
            camera.code = code;
            self.refresh();
        }
    }

    /// Where its video is, for its `video` to say.
    pub fn set_video_clock(&mut self, clock: VideoClock) {
        self.store.data_mut().video.clock = clock;
    }

    /// What the phone's speaker plays, for its `audio` to read.
    pub fn set_audio(&mut self, audio: AudioView) {
        self.store.data_mut().audio = audio;
    }

    /// Next or Previous asked for on the headphones while its song plays,
    /// for its `skipped` to say at its next update.
    pub fn skip(&mut self, skip: Skip) {
        self.store.data_mut().skip(skip);
    }

    /// Where the file an app names by `path` is on the device: a shared one,
    /// or one of its own (`~/…`); none for one it may not reach.
    #[must_use]
    pub fn file_at(&self, path: &str) -> Option<PathBuf> {
        self.store.data().shared_at(path)
    }

    /// What it asked of the phone's sound since it was last asked, in
    /// order.
    pub fn take_audio_asks(&mut self) -> Vec<AudioAsk> {
        std::mem::take(&mut self.store.data_mut().requests.audio)
    }

    /// What it asked of its video since it was last asked, in order.
    pub fn take_video_asks(&mut self) -> Vec<VideoAsk> {
        std::mem::take(&mut self.store.data_mut().requests.video)
    }

    /// A frame of its video, put in its view's place: `rgba`, `width` by
    /// `height`. Whether it plays one.
    pub fn put_video_frame(&mut self, width: u32, height: u32, rgba: Vec<u8>) -> bool {
        let frame = Bitmap::from_rgba(width, height, rgba);
        frame.is_some_and(|frame| self.store.data_mut().show_video(frame))
    }

    /// Its video ended, or could not play: its last frame stays.
    pub fn video_ended(&mut self) {
        self.store.data_mut().video.playing = false;
    }

    /// What it asked of the microphone since it was last asked, in order.
    pub fn take_recorder_asks(&mut self) -> Vec<RecorderAsk> {
        std::mem::take(&mut self.store.data_mut().requests.recorder)
    }

    /// How its recording goes on, for its `now` to say.
    pub fn set_recording(&mut self, recording: Recording) {
        self.store.data_mut().recorder.going = Some(recording);
    }

    /// Its recording ended, `ms` long in its file, or 0 when there is none;
    /// an update asked for, for it to see.
    pub fn recording_ended(&mut self, ms: u32) {
        let recorder = &mut self.store.data_mut().recorder;
        (recorder.going, recorder.ended) = (None, Some(ms));
        self.store.data_mut().shared.private.changed();
        self.refresh();
    }

    /// Whether the device records films and makes videos of others, for
    /// `camera`'s `start-film` and `video`'s `make` and `frames`: not, until
    /// this says so.
    pub fn offer_films(&mut self, makes: bool) {
        self.store.data_mut().films.offered = makes;
    }

    /// What it asked of its films since it was last asked, in order.
    pub fn take_film_asks(&mut self) -> Vec<FilmAsk> {
        std::mem::take(&mut self.store.data_mut().requests.films)
    }

    /// How the film it records goes on, for its `film` to say.
    pub fn set_film(&mut self, filming: Filming) {
        self.store.data_mut().films.going = Some(filming);
    }

    /// The film it recorded ended, `ms` long in its file, or 0 when there is
    /// none; an update asked for, for it to see.
    pub fn film_ended(&mut self, ms: u32) {
        let state = self.store.data_mut();
        (state.films.going, state.films.ended) = (None, Some(ms));
        state.shared.private.changed();
        self.refresh();
    }

    /// How far the video of that number, made of another, is; an update
    /// asked for, for it to see.
    pub fn film_made(&mut self, id: u32, made: Made) {
        let state = self.store.data_mut();
        if let Some(its) = state.films.making.iter_mut().find(|(its, _)| *its == id) {
            its.1 = made;
            if !matches!(made, Made::Going(_)) {
                state.shared.private.changed();
            }
            self.refresh();
        }
    }

    /// What a video of its shows at a moment it asked for, `rgba`, `width`
    /// by `height`, in the place of its clear picture of that number.
    /// Whether it still has it, and its page is to be drawn again.
    pub fn put_film_picture(
        &mut self,
        picture: u32,
        (width, height): (u32, u32),
        rgba: Vec<u8>,
    ) -> bool {
        let frame = Bitmap::from_rgba(width, height, rgba);
        frame.is_some_and(|frame| self.store.data_mut().images.replace(picture, frame))
    }

    /// Whether the device has a web engine, for an app that needs `web`.
    pub fn offer_web(&mut self, engine: bool) {
        self.store.data_mut().web.engine = engine;
    }

    /// What it asked of the web engine since it was last asked, in order.
    pub fn take_web_asks(&mut self) -> Vec<WebAsk> {
        std::mem::take(&mut self.store.data_mut().requests.web)
    }

    /// Its tabs, for the embedder to change as the engine says; an update
    /// asked for, for it to see.
    pub fn web_tabs(&mut self) -> &mut Vec<WebTab> {
        self.refresh();
        &mut self.store.data_mut().web.tabs
    }

    /// A tab one of its pages opened at `address`: its number.
    pub fn web_opened(&mut self, address: String) -> u32 {
        self.refresh();
        self.store.data_mut().web.opened(address)
    }

    /// How its `tab` looks now, for its pictures of its tabs.
    pub fn put_tab_picture(&mut self, tab: u32, picture: Bitmap) {
        self.refresh();
        self.store.data_mut().put_tab_picture(tab, picture);
    }

    /// What became of a file downloaded from the web; an update asked for,
    /// for it to see.
    pub fn web_download_changed(&mut self, download: WebDownload) {
        self.refresh();
        self.store.data_mut().web.download_changed(download);
    }

    /// What it copied since it was last asked (`clipboard`), for the
    /// embedder to put on its device's clipboard.
    pub fn take_copied(&mut self) -> Option<Copied> {
        self.store.data_mut().requests.copied.take()
    }

    /// Whether its page is to be in no picture of the screen (`secrecy`): the
    /// embedder's screenshots, its recordings, its cards of the apps open.
    #[must_use]
    pub fn hides(&self) -> bool {
        self.store.data().secrecy == secrecy::Secrecy::Hidden
    }

    /// What it said at a glance since it was last asked (`glance`), for the
    /// embedder to keep for its widget; none when it said nothing new.
    pub fn take_glance(&mut self) -> Option<GlanceAsk> {
        self.store.data_mut().requests.glance.take()
    }

    /// The picker it asked for since it was last asked (`pick`): the
    /// embedder shows its device's, and says what became of it with
    /// [`App::answer_pick`].
    pub fn take_pick_asks(&mut self) -> Vec<PickAsk> {
        std::mem::take(&mut self.store.data_mut().requests.pick)
    }

    /// Where the picture it offered for the wallpaper since it was last
    /// asked is, if it did (`wallpaper`): the embedder shows it in its own
    /// editor.
    pub fn take_wallpaper_offer(&mut self) -> Option<PathBuf> {
        self.store.data_mut().wallpaper.asked.take()
    }

    /// What became of the picker `id`, kept for the app to read; an update
    /// asked for, for it to. Whether it was the app's picker open.
    pub fn answer_pick(&mut self, id: u32, picked: Picked) -> bool {
        let answered = self.store.data_mut().picks.answer(id, picked);
        if answered {
            self.refresh();
        }
        answered
    }

    /// Another app it asked to open, by its source.
    pub fn take_open_request(&mut self) -> Option<String> {
        self.store.data_mut().requests.open.take()
    }

    /// What it asked the app it opens be opened with (`launch`), if it did.
    pub fn take_open_argument(&mut self) -> Option<String> {
        self.store.data_mut().requests.open_argument.take()
    }

    /// The address of the link to the web tapped on its page since it was
    /// last asked, for the device's browser; a link to anything else goes
    /// nowhere.
    pub fn take_link(&mut self) -> Option<String> {
        let tapped = self.store.data_mut().document.take_pending_open()?;
        launch::is_web(&tapped).then_some(tapped)
    }

    /// It opened by another app with `argument`, which it reads once; an
    /// update asked for, for it to.
    pub fn give_argument(&mut self, argument: String) {
        self.store.data_mut().argument = Some(argument);
        self.refresh();
    }

    /// What it shares, if it did since it was last asked: for the person to
    /// say with which app (`share`).
    pub fn take_share(&mut self) -> Option<Offer> {
        self.store.data_mut().requests.share.take()
    }

    /// What another app shared, its files copied among this one's by
    /// [`share_into`], for it to read once; an update asked for, for it to.
    pub fn give_shared(&mut self, given: Given) {
        let state = self.store.data_mut();
        state.given = Some(given);
        state.shared.private.changed();
        self.refresh();
    }

    /// Every key it keeps in its store, in order, with its value.
    #[must_use]
    pub fn stored(&self) -> Vec<(String, String)> {
        let storage = &self.store.data().storage;
        let keys = storage.keys().into_iter();
        keys.filter_map(|key| storage.get(&key).map(|value| (key, value))).collect()
    }

    /// Its notifications numbered on from `last`: that of the last the phone
    /// still shows of it, posted before it was started. To be told before
    /// its first update.
    pub fn number_notices_from(&mut self, last: u32) {
        self.store.data_mut().posted = last;
    }

    /// What it posted and cancelled of its notifications since it was last
    /// asked, in order.
    pub fn take_notices(&mut self) -> Vec<Notice> {
        std::mem::take(&mut self.store.data_mut().requests.notices)
    }

    /// An update asked for now, with no event: what it was given changed
    /// (the phone's settings), and its page should say so.
    pub fn refresh(&mut self) {
        self.store.data_mut().requests.frame_at = Some(Instant::now());
    }

    /// The phone as it is now, given to it before it runs: what its
    /// `locale`, `time-zone`, `utc-offset`, `list-apps` and `system` read,
    /// once the phone's language or time zone changed while it was open.
    pub fn set_context(&mut self, context: Context) {
        self.store.data_mut().context = context;
    }

    /// The phone's calls, messages and place as they are now, given to it
    /// before it runs: what its `telephony`, `messaging` and `location`
    /// read.
    pub fn set_phone(&mut self, phone: PhoneView) {
        self.store.data_mut().phone = phone;
    }

    /// What it dialed and sent since it was last asked, in order.
    pub fn take_phone_asks(&mut self) -> Vec<PhoneAsk> {
        std::mem::take(&mut self.store.data_mut().requests.phone)
    }

    /// The phone's store as it is now, given to it before it runs: what
    /// its `store` reads.
    pub fn set_store(&mut self, store: StoreView) {
        self.store.data_mut().store = store;
    }

    /// A picture its Store app asked for ([`StoreAsk::Picture`]), as
    /// [`StoreShown::read`] read it, or none when it did not come; an
    /// update asked for, for it to be shown.
    pub fn give_store_picture(&mut self, asked: &StoreShown, picture: Option<Bitmap>) {
        let state = self.store.data_mut();
        let handle = picture.map(|picture| state.images.insert(picture));
        state.store_pictures.came(asked, handle);
        if handle.is_some() {
            self.refresh();
        }
    }

    /// The repository reached again: its pictures that did not come asked
    /// for again as they are shown.
    pub fn retry_store_pictures(&mut self) {
        self.store.data_mut().store_pictures.forget_missing();
        self.refresh();
    }

    /// How many of the screen's pixels a pixel of its page is, for the
    /// repository's pictures to be sharp on it.
    pub fn set_store_density(&mut self, density: f32) {
        if self.store.data_mut().store_pictures.set_density(density) {
            self.refresh();
        }
    }

    /// What it asked of the phone's Wi-Fi, its updates and a factory reset
    /// since it was last asked, in order.
    pub fn take_system_asks(&mut self) -> Vec<SystemAsk> {
        std::mem::take(&mut self.store.data_mut().requests.system)
    }

    /// What it asked of the phone's store since it was last asked, in
    /// order.
    pub fn take_store_asks(&mut self) -> Vec<StoreAsk> {
        std::mem::take(&mut self.store.data_mut().requests.store)
    }

    /// The phone's settings, as they are now, given to it before it runs:
    /// what its `system` reads.
    pub fn set_system(&mut self, system: System) {
        self.store.data_mut().context.system = system;
    }

    /// The phone's settings as it changed them since it was last asked;
    /// `None` when it changed none.
    pub fn take_system_change(&mut self) -> Option<System> {
        let state = self.store.data_mut();
        std::mem::take(&mut state.requests.system_changed).then(|| state.context.system.clone())
    }

    /// The screen lock it asked for the phone's pad to set since it was
    /// last asked, if it did.
    pub fn take_screen_lock_request(&mut self) -> Option<LockKind> {
        self.store.data_mut().requests.screen_lock.take()
    }

    /// When it asked to be woken since it was last asked, as now-millis
    /// counts; 0 for no more wakes.
    pub fn take_wake_request(&mut self) -> Option<i64> {
        self.store.data_mut().requests.wake_at.take()
    }

    /// What it asked of its alarm since it was last asked, in order.
    pub fn take_alarm_requests(&mut self) -> Vec<AlarmRequest> {
        std::mem::take(&mut self.store.data_mut().requests.alarm)
    }

    /// What was pressed on the screen of its timer that rang, for its
    /// `alarm` to read once.
    pub fn answer_alarm(&mut self, answer: AlarmAnswer) {
        self.store.data_mut().answered = Some(answer);
    }

    /// Until when it asked the phone to be quiet, as now-millis counts, if
    /// it asked since it was last asked; 0 for no more.
    pub fn take_hush(&mut self) -> Option<i64> {
        self.store.data_mut().requests.hush.take()
    }

    /// Its alarm as the phone keeps it, for its `alarm` to read.
    pub fn set_alarm_state(&mut self, alarm: AlarmState) {
        self.store.data_mut().alarm = alarm;
    }

    /// Runs its `update` as a wake it asked for, off the screen: `woken`
    /// says so while it runs.
    ///
    /// # Errors
    ///
    /// When it traps or runs past its time.
    pub fn wake(&mut self) -> Result<(), AppError> {
        self.store.data_mut().woken = true;
        let result = self.update();
        self.store.data_mut().woken = false;
        result
    }

    /// What it logged since it was last asked.
    pub fn take_logs(&mut self) -> Vec<String> {
        std::mem::take(&mut self.store.data_mut().requests.logs)
    }

    /// The bytes its `fetch` sent and received since it was last asked,
    /// over their connections: TLS's own with them, not TCP's and IP's
    /// headers; a request's once it is answered.
    #[must_use]
    pub fn take_carried(&self) -> u64 {
        self.store.data().fetches.take_carried()
    }
}

/// The phone's world and WASI 0.2, which components from languages with a
/// runtime import.
fn linker(engine: &Engine) -> wasmtime::Result<Linker<AppState>> {
    let mut linker = Linker::new(engine);
    PhoneApp::add_to_linker::<AppState, HasSelf<AppState>>(&mut linker, |state| state)?;
    wasmtime_wasi::p2::add_to_linker_sync(&mut linker)?;
    Ok(linker)
}

/// What is done with an app that ran to the end of its time, of which the
/// device worked `spent` for it: that much is no time of its own, and it may
/// go on for as long; one that had it all to itself is stuck, and stopped.
fn past_its_time(spent: Duration) -> UpdateDeadline {
    match u64::try_from(spent.as_millis() / EPOCH_TICK.as_millis()).unwrap_or(u64::MAX) {
        0 => UpdateDeadline::Interrupt,
        ticks => UpdateDeadline::Continue(ticks),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_device_does_for_an_app_is_none_of_the_apps_time() {
        let more = |spent| match past_its_time(Duration::from_millis(spent)) {
            UpdateDeadline::Continue(ticks) => ticks,
            _ => 0,
        };
        assert_eq!([0, 9, 930].map(more), [0, 0, 93]);
    }
}
