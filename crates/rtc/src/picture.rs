//! The two pictures of a line, as whoever has the camera and the screen
//! gives and takes them: each frame made and read by a codec of theirs, for
//! VP8, on threads of their own. Whether the camera is on, and which it is,
//! is the line's to say, as its voice says whether it is muted.

use std::collections::VecDeque;
use std::fmt::{self, Debug, Formatter};
use std::io;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::rate;
use crate::talk::{Ask, Asks};
use crate::voice::lock;

/// The most frames that wait to be decoded: more, and what reads them is
/// too slow, or gone.
const MOST: usize = 60;

/// A frame of VP8: whether it stands alone, or is made of the one before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub key: bool,
    pub data: Vec<u8>,
}

/// A line's pictures. Its two sides are each for a thread of their own.
#[derive(Clone)]
pub struct Picture(Arc<Shared>);

struct Shared {
    came: Mutex<VecDeque<Frame>>,
    comes: Condvar,
    /// Whether this one's is sent, and the other's taken, as the two agreed.
    sent: AtomicBool,
    taken: AtomicBool,
    connected: AtomicBool,
    /// Whether this one has a camera for it.
    films: bool,
    /// Whether this one's camera is on, and whether it is the front one.
    filmed: AtomicBool,
    front: AtomicBool,
    /// Whether the other's is looked at.
    watched: AtomicBool,
    kbits: AtomicU32,
    /// Whether the other asked for a frame that stands alone.
    key: AtomicBool,
    asks: Asks,
    /// Whether it is on no line.
    alone: bool,
}

impl Debug for Picture {
    fn fmt(&self, out: &mut Formatter<'_>) -> fmt::Result {
        let mut picture = out.debug_struct("Picture");
        picture.field("sent", &self.is_sent()).field("taken", &self.is_taken());
        picture.field("filmed", &self.is_filmed()).field("front", &self.is_front()).finish()
    }
}

impl PartialEq for Picture {
    /// Whether both are the same line's.
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Picture {}

impl Picture {
    /// Pictures on no line, as if it were connected to itself: what is sent
    /// comes back. For the tests of who has the camera and the screen.
    ///
    /// # Errors
    ///
    /// When the system gives it nothing to wait on.
    pub fn on_no_line() -> io::Result<Self> {
        let mut picture = Self::new(true, Asks::new()?.1);
        if let Some(shared) = Arc::get_mut(&mut picture.0) {
            shared.alone = true;
        }
        picture.agree(true, true);
        picture.connect(true);
        Ok(picture)
    }

    pub(crate) fn new(films: bool, asks: Asks) -> Self {
        Self(Arc::new(Shared {
            came: Mutex::default(),
            comes: Condvar::new(),
            sent: AtomicBool::default(),
            taken: AtomicBool::default(),
            connected: AtomicBool::default(),
            films,
            filmed: AtomicBool::new(true),
            front: AtomicBool::new(true),
            watched: AtomicBool::new(true),
            kbits: AtomicU32::new(rate::BEGINS),
            key: AtomicBool::default(),
            asks,
            alone: false,
        }))
    }

    /// Whether what the camera sees goes to the other now, if it is on: they
    /// take it, and the two are connected.
    #[must_use]
    pub fn is_sent(&self) -> bool {
        self.is_connected() && self.0.sent.load(Ordering::Relaxed)
    }

    /// Whether the other may send theirs.
    #[must_use]
    pub fn is_taken(&self) -> bool {
        self.is_connected() && self.0.taken.load(Ordering::Relaxed)
    }

    fn is_connected(&self) -> bool {
        self.0.connected.load(Ordering::Relaxed)
    }

    pub(crate) fn agree(&self, sent: bool, taken: bool) {
        self.0.sent.store(sent, Ordering::Relaxed);
        self.0.taken.store(taken, Ordering::Relaxed);
    }

    pub(crate) fn connect(&self, connected: bool) {
        self.0.connected.store(connected, Ordering::Relaxed);
        self.0.comes.notify_all();
    }

    /// Whether the camera is on for the line, as at first, if it has any use
    /// for one: from before the two are connected. And whether it is the one
    /// on the front, as at first.
    #[must_use]
    pub fn is_filmed(&self) -> bool {
        self.0.films && self.0.filmed.load(Ordering::Relaxed)
    }

    #[must_use]
    pub fn is_front(&self) -> bool {
        self.0.front.load(Ordering::Relaxed)
    }

    pub fn film(&self, on: bool) {
        self.0.filmed.store(on, Ordering::Relaxed);
    }

    pub fn use_front(&self, front: bool) {
        self.0.front.store(front, Ordering::Relaxed);
    }

    /// `frame` sent, of what was seen at `at`.
    pub fn send(&self, frame: Frame, at: Instant) {
        if self.0.alone {
            self.came(frame);
        } else if self.is_sent() {
            self.0.asks.tell(Ask::Show(frame, at));
        }
    }

    /// How many kbit/s what is sent may have now.
    #[must_use]
    pub fn kbits(&self) -> u32 {
        self.0.kbits.load(Ordering::Relaxed)
    }

    pub(crate) fn set_kbits(&self, kbits: u32) {
        self.0.kbits.store(kbits, Ordering::Relaxed);
    }

    /// Whether the next frame sent is to stand alone, as the other asked:
    /// said once.
    #[must_use]
    pub fn takes_key(&self) -> bool {
        self.0.key.swap(false, Ordering::Relaxed)
    }

    pub(crate) fn want_key(&self) {
        self.0.key.store(true, Ordering::Relaxed);
    }

    /// The other's next frame, waited for as long as that; none when it did
    /// not come by then.
    #[must_use]
    pub fn next(&self, wait: Duration) -> Option<Frame> {
        let came = lock(&self.0.came);
        let nothing = |came: &mut VecDeque<Frame>| came.is_empty();
        let waited = self.0.comes.wait_timeout_while(came, wait, nothing);
        waited.unwrap_or_else(PoisonError::into_inner).0.pop_front()
    }

    /// Whether another frame waits after the one taken last: that one need
    /// not be shown.
    #[must_use]
    pub fn has_next(&self) -> bool {
        !lock(&self.0.came).is_empty()
    }

    pub(crate) fn came(&self, frame: Frame) {
        let mut came = lock(&self.0.came);
        if frame.key {
            // Those before it are nothing any more.
            came.clear();
        }
        if came.len() >= MOST {
            came.clear();
            drop(came);
            return self.lose();
        }
        came.push_back(frame);
        self.0.comes.notify_all();
    }

    /// What the codec was given it could not read: the other is asked for a
    /// frame that stands alone.
    pub fn lose(&self) {
        if self.0.alone {
            self.want_key();
        }
        self.0.asks.tell(Ask::Key);
    }

    /// Whether the other's is looked at, as at first. While it is not, none
    /// of it is kept.
    pub fn watch(&self, seen: bool) {
        if self.0.watched.swap(seen, Ordering::Relaxed) != seen {
            lock(&self.0.came).clear();
            self.lose();
        }
    }

    #[must_use]
    pub fn is_watched(&self) -> bool {
        self.0.watched.load(Ordering::Relaxed)
    }
}
