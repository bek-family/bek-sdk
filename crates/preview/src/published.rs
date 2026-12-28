//! What the preview shows its readers, made by the session's thread after
//! each change and read by the server's: the screen as a PNG, the state,
//! the page's nodes, the log and the store. A reader waits for a version
//! newer than the one it has.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use render::Canvas;
use serde::Serialize;

use crate::log::Line;
use crate::session::{Identity, Session, Timing};
use crate::settings::Settings;

/// How many log lines the readers are given at the most.
const LOG_KEPT: usize = 2000;

/// The state, as `/api/state` gives it.
#[derive(Serialize)]
struct State<'a> {
    version: u64,
    /// The screen's version: a new one when its pixels changed.
    screen: u64,
    app: &'a Identity,
    running: bool,
    /// Why the app is not running, when it is not.
    error: Option<&'a str>,
    /// Whether something of the page has the finger put down on it.
    finger: bool,
    settings: &'a Settings,
    timing: Timing,
    /// The number of the last log line.
    last_log: u64,
}

/// One version of what is shown.
#[derive(Default)]
pub struct Published {
    pub version: u64,
    pub screen_version: u64,
    /// A hash of the screen's pixels, to tell a new picture from the same.
    screen_hash: u64,
    pub state: String,
    /// The settings the app is shown with, for an action that changes some.
    pub settings: Settings,
    pub png: Vec<u8>,
    pub nodes: String,
    pub outline: String,
    pub stored: String,
    pub logs: Vec<Line>,
}

/// The version shown, and the readers waiting for a newer one.
#[derive(Default)]
pub struct Shared {
    published: Mutex<Published>,
    changed: Condvar,
}

impl Shared {
    /// What is shown now.
    pub fn now(&self) -> MutexGuard<'_, Published> {
        self.published.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What is shown once its version is past `after`, or after `longest`
    /// as it is then.
    pub fn after(&self, after: u64, longest: Duration) -> MutexGuard<'_, Published> {
        let (published, _) = self
            .changed
            .wait_timeout_while(self.now(), longest, |published| published.version <= after)
            .unwrap_or_else(PoisonError::into_inner);
        published
    }

    /// The session shown, as a new version; its number.
    pub fn publish(&self, session: &mut Session) -> u64 {
        let screen_hash = hash(session.screen().rgba());
        let nodes = serde_json::to_string(&session.nodes()).unwrap_or_default();
        let outline = session.outline();
        let stored = serde_json::to_string(&session.stored()).unwrap_or_default();
        let mut published = self.now();
        let last = published.logs.last().map_or(0, |line| line.number);
        published.logs.extend(session.log().since(last));
        let excess = published.logs.len().saturating_sub(LOG_KEPT);
        published.logs.drain(..excess);
        if screen_hash != published.screen_hash || published.png.is_empty() {
            published.png = png(session.screen());
            published.screen_hash = screen_hash;
            published.screen_version += 1;
        }
        published.version += 1;
        published.state = state(session, &published);
        published.settings = session.settings().clone();
        (published.nodes, published.outline, published.stored) = (nodes, outline, stored);
        let version = published.version;
        drop(published);
        self.changed.notify_all();
        version
    }
}

fn state(session: &Session, published: &Published) -> String {
    let state = State {
        version: published.version,
        screen: published.screen_version,
        app: session.identity(),
        running: session.failure().is_none(),
        error: session.failure(),
        finger: session.has_finger(),
        settings: session.settings(),
        timing: session.timing(),
        last_log: session.log().last(),
    };
    serde_json::to_string(&state).unwrap_or_default()
}

/// The screen as a PNG, made quickly rather than small: it goes no further
/// than this computer.
pub fn png(canvas: &Canvas) -> Vec<u8> {
    use image::ImageEncoder as _;
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let mut out = Vec::new();
    let encoder = PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Sub);
    let written = encoder.write_image(
        canvas.rgba(),
        canvas.width(),
        canvas.height(),
        image::ExtendedColorType::Rgba8,
    );
    if written.is_err() {
        out.clear();
    }
    out
}

/// FNV-1a over the pixels.
fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The screen hashed, as a test's golden file names a shot by: its size
/// and its pixels, FNV-1a, in hexadecimal; the same screen, the same hash,
/// on any computer.
#[must_use]
pub fn golden_hash(canvas: &Canvas) -> String {
    let size = [canvas.width().to_le_bytes(), canvas.height().to_le_bytes()].concat();
    format!("{:016x}", hash(&[size.as_slice(), canvas.rgba()].concat()))
}
