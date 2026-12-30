//! What the host keeps for one app while it runs: its page, its pictures,
//! its store, what the system told it, what it asked of the system, and
//! its WASI context.

use std::collections::VecDeque;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use page::Images;
use page::dom::Document;
use wasmtime::StoreLimits;
use wasmtime::component::ResourceTable;
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};

use crate::calls::{PhoneAsk, PhoneView};
use crate::camera::{CameraAsk, CameraState};
use crate::clipboard::Copied;
use crate::contacts::Faces;
use crate::files::Shared;
use crate::filming::{FilmAsk, Films};
use crate::glance::GlanceAsk;
use crate::media::{AudioAsk, AudioView, Skip, VideoAsk, VideoState};
use crate::moving::Moves;
use crate::net::{Fetches, Transfers};
use crate::own::OwnFiles;
use crate::pick::{PickAsk, Picks};
use crate::recorder::{RecorderAsk, RecorderState};
use crate::rtc::Lines;
use crate::secrecy::Secrecy;
use crate::share::{Given, Offer};
use crate::socket::Sockets;
use crate::storage::Storage;
use crate::store::{StoreAsk, StorePictures, StoreView};
use crate::system::{LockKind, System, SystemAsk};
use crate::wallpaper::Offers;
use crate::web::{WebAsk, WebState};
use crate::words::Words;

/// What the system tells an app about where it runs.
#[derive(Clone, Debug)]
pub struct Context {
    /// The phone's language and region, BCP 47: `uz-UZ`.
    pub locale: String,
    /// The phone's time zone, IANA: `Asia/Tashkent`.
    pub time_zone: String,
    /// Minutes east of UTC in that zone now.
    pub utc_offset: i32,
    /// The moment `now-millis` stands still at, for a test; `None` for the
    /// real time.
    pub fixed_millis: Option<i64>,
    /// The apps on the phone, for `list-apps` and `app-info`.
    pub catalog: Vec<CatalogEntry>,
    /// The phone's own settings, for its Settings app (`system`).
    pub system: System,
}

/// An app on the phone, as another app may see it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogEntry {
    pub name: String,
    /// Its component's file name, which `open-app` names it by.
    pub source: String,
    pub description: String,
    pub version: String,
    pub publisher: String,
}

/// What an app asked of its notifications.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    /// A notification posted: its number, its title and its text, and what
    /// the app is opened with as it is tapped, if it is of something.
    Post { id: u32, title: String, text: String, opens: Option<String> },
    /// The app's notification of that number taken away.
    Cancel { id: u32 },
}

/// What an app asked of its alarm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AlarmRequest {
    /// Its alarm to ring at `at_millis` (as now-millis counts), `label`
    /// under the time; 0 takes it away.
    Set { at_millis: i64, label: String, manner: AlarmManner },
    /// Its alarm rung now.
    Ring { label: String, manner: AlarmManner },
    /// Its alarm, ringing or snoozed, over.
    Dismiss,
    /// The tone of that name heard once; "" for none any more.
    Try(String),
}

/// How an alarm rings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlarmManner {
    /// Whether it is a timer's end rather than a clock's alarm.
    pub timer: bool,
    /// The line under its label.
    pub detail: String,
    /// Its tone's name; empty for the one chosen in Settings.
    pub tone: String,
    pub buzzes: bool,
    /// How long its snooze waits.
    pub snooze_minutes: u8,
}

impl Default for AlarmManner {
    fn default() -> Self {
        let (detail, tone) = (String::new(), String::new());
        Self { timer: false, detail, tone, buzzes: true, snooze_minutes: 10 }
    }
}

/// What was pressed on the screen of an app's timer that rang.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlarmAnswer {
    Stop,
    Again,
    MinuteMore,
    Rest,
}

/// Its alarm as the phone keeps it: when it rings, and when a snoozed one
/// rings again, as now-millis counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AlarmState {
    pub next: Option<i64>,
    pub snoozed: Option<i64>,
}

/// What an app asked of the system since it was last asked.
#[derive(Debug, Default)]
pub struct Requests {
    /// When it wants its next update, with or without events.
    pub frame_at: Option<Instant>,
    /// Another app it asked to open, by its source (its name), and what
    /// it asked it opened with (`launch`), if it did.
    pub open: Option<String>,
    pub open_argument: Option<String>,
    /// Whether it asked to know where the phone is: it may ask again.
    pub place: bool,
    /// What it shares (`share`), if it did.
    pub share: Option<Offer>,
    /// What it logged.
    pub logs: Vec<String>,
    /// What it posted and cancelled, in order.
    pub notices: Vec<Notice>,
    /// Whether it changed one of the phone's settings (`system`).
    pub system_changed: bool,
    /// The screen lock it asked for the phone's pad to set.
    pub screen_lock: Option<LockKind>,
    /// When it asked to be woken, as now-millis counts; 0 for no more.
    pub wake_at: Option<i64>,
    /// What it asked of its alarm, in order.
    pub alarm: Vec<AlarmRequest>,
    /// Until when it asked the phone to be quiet (`notify.hush`), as
    /// now-millis counts; 0 for no more.
    pub hush: Option<i64>,
    /// What it asked of the phone's store, in order.
    pub store: Vec<StoreAsk>,
    /// What it asked of the phone's Wi-Fi and updates, in order
    /// (`system`).
    pub system: Vec<SystemAsk>,
    /// What it dialed and sent, in order.
    pub phone: Vec<PhoneAsk>,
    /// What it asked of the camera, the phone's sound and its video, in
    /// order.
    pub camera: Vec<CameraAsk>,
    pub audio: Vec<AudioAsk>,
    pub video: Vec<VideoAsk>,
    /// What it asked of the microphone, in order.
    pub recorder: Vec<RecorderAsk>,
    /// What it asked of its films, in order.
    pub films: Vec<FilmAsk>,
    /// What it asked of the web engine, in order.
    pub web: Vec<WebAsk>,
    /// The picker it asked for (`pick`), if it did.
    pub pick: Vec<PickAsk>,
    /// What it copied last (`clipboard`), if it did.
    pub copied: Option<Copied>,
    /// What it said last at a glance (`glance`), if it did.
    pub glance: Option<GlanceAsk>,
}

/// The soonest an app's `request-frame` is honoured: one frame at 60 Hz.
const MIN_FRAME: Duration = Duration::from_millis(16);

pub struct AppState {
    pub document: Document,
    pub images: Images,
    /// Those of its pictures that move.
    pub moves: Moves,
    pub storage: Storage,
    /// Its requests to the network.
    pub fetches: Fetches,
    /// Its files on their way to its servers and from them (`transfer`).
    pub transfers: Transfers,
    /// Its connections kept open (`socket`).
    pub sockets: Sockets,
    /// Its lines to other devices, and who calls by it (`rtc`).
    pub lines: Lines,
    pub context: Context,
    pub requests: Requests,
    /// What its manifest says it may do more than draw: `notify`, …
    pub needs: Vec<String>,
    /// The number of its last notification: each one's is new.
    pub posted: u32,
    /// Whether this update is a wake the app asked for (`background`).
    pub woken: bool,
    /// Whether this update answers what the person did on its page: only
    /// then does it copy (`clipboard`).
    pub answering: bool,
    /// Its alarm, as the phone keeps it; and what was pressed on its
    /// timer's screen, until it hears it.
    pub alarm: AlarmState,
    pub answered: Option<AlarmAnswer>,
    /// The phone's store, for its Store app (`store`).
    pub store: StoreView,
    pub store_pictures: StorePictures,
    /// The phone's calls, messages and place, and the pictures of people
    /// it was given.
    pub phone: PhoneView,
    pub faces: Faces,
    /// The phone's shared files, its camera, what its speaker plays, and
    /// the app's video.
    pub shared: Shared,
    pub camera: CameraState,
    pub audio: AudioView,
    /// Whether it had one of its own files played.
    pub sounded: bool,
    /// What the person asked for on their headphones, for it to take.
    pub skips: VecDeque<Skip>,
    pub video: VideoState,
    /// The microphone, as it records with it.
    pub recorder: RecorderState,
    /// The videos it records and has made, to be sent.
    pub films: Films,
    /// Its tabs of the web.
    pub web: WebState,
    /// What another app opened it with, until it reads it.
    pub argument: Option<String>,
    /// What another app shared with it, until it reads it.
    pub given: Option<Given>,
    /// Its pickers (`pick`): whether the device has one, and what came of
    /// them.
    pub picks: Picks,
    /// Its pictures of how the phone looks, and what it offers for the
    /// wallpaper (`wallpaper`).
    pub wallpaper: Offers,
    /// Whether its page is to be in no picture of the screen (`secrecy`).
    pub secrecy: Secrecy,
    /// Its own files: markup, style, translations; and its words, read
    /// from those.
    pub own: OwnFiles,
    pub words: Words,
    pub limits: StoreLimits,
    /// What it has of WASI, which is nothing of the phone; and what it holds
    /// of the host by number.
    wasi: (WasiCtx, ResourceTable),
}

impl AppState {
    #[must_use]
    pub fn new(
        storage: Storage,
        fetches: Fetches,
        context: Context,
        needs: Vec<String>,
        limits: StoreLimits,
    ) -> Self {
        Self {
            document: Document::new(),
            images: Images::default(),
            moves: Moves::default(),
            storage,
            fetches,
            transfers: Transfers::default(),
            sockets: Sockets::default(),
            lines: Lines::default(),
            context,
            requests: Requests::default(),
            needs,
            posted: 0,
            woken: false,
            answering: false,
            alarm: AlarmState::default(),
            answered: None,
            store: StoreView::default(),
            store_pictures: StorePictures::default(),
            phone: PhoneView::default(),
            faces: Faces::default(),
            shared: Shared::default(),
            camera: CameraState::default(),
            audio: AudioView::default(),
            sounded: false,
            skips: VecDeque::new(),
            video: VideoState::default(),
            recorder: RecorderState::default(),
            films: Films::default(),
            web: WebState::default(),
            argument: None,
            given: None,
            picks: Picks::default(),
            wallpaper: Offers::default(),
            secrecy: Secrecy::default(),
            own: OwnFiles::default(),
            words: Words::default(),
            limits,
            wasi: (WasiCtx::builder().build(), ResourceTable::new()),
        }
    }

    /// Whether its manifest says it may do `what`.
    #[must_use]
    pub fn may(&self, what: &str) -> bool {
        self.needs.iter().any(|need| need == what)
    }

    /// Milliseconds since 1970, as the app sees them.
    #[must_use]
    pub fn now_millis(&self) -> i64 {
        self.context.fixed_millis.unwrap_or_else(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |since| i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
        })
    }

    /// The app wants an update `after` from now, or sooner if it already
    /// asked for one sooner.
    pub fn frame_after(&mut self, after: Duration) {
        let at = Instant::now() + after.max(MIN_FRAME);
        self.requests.frame_at = Some(self.requests.frame_at.map_or(at, |earlier| earlier.min(at)));
    }
}

impl WasiView for AppState {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView { ctx: &mut self.wasi.0, table: &mut self.wasi.1 }
    }
}
