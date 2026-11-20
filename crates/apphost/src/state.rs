//! What the host keeps for one app while it runs: its page, its pictures,
//! its store, what the system told it, what it asked of the system, and
//! its WASI context.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use page::Images;
use page::dom::Document;
use wasmtime::StoreLimits;
use wasmtime::component::ResourceTable;
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};

use crate::storage::Storage;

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

/// What an app asked of the system since it was last asked.
#[derive(Debug, Default)]
pub struct Requests {
    /// When it wants its next update, with or without events.
    pub frame_at: Option<Instant>,
    /// Another app it asked to open, by its source.
    pub open: Option<String>,
    /// What it logged.
    pub logs: Vec<String>,
}

/// The soonest an app's `request-frame` is honoured: one frame at 60 Hz.
const MIN_FRAME: Duration = Duration::from_millis(16);

pub struct AppState {
    pub document: Document,
    pub images: Images,
    pub storage: Storage,
    pub context: Context,
    pub requests: Requests,
    pub limits: StoreLimits,
    wasi: WasiCtx,
    table: ResourceTable,
}

impl AppState {
    #[must_use]
    pub fn new(storage: Storage, context: Context, limits: StoreLimits) -> Self {
        Self {
            document: Document::new(),
            images: Images::default(),
            storage,
            context,
            requests: Requests::default(),
            limits,
            wasi: WasiCtx::builder().build(),
            table: ResourceTable::new(),
        }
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
        WasiCtxView { ctx: &mut self.wasi, table: &mut self.table }
    }
}
