//! The two pictures of a line, as whoever has the camera and the screen
//! gives and takes them: each frame made and read by a codec of theirs, on
//! threads of their own. Whether the camera is on, and which it is, is the
//! line's to say, as its voice says whether it is muted. The line may be
//! another's than this crate's, which carries them its own way ([`Carrier`]):
//! a call's of the phone itself, H.264.

use std::collections::VecDeque;
use std::fmt::{self, Debug, Formatter};
use std::io;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::rate;
use crate::voice::lock;

/// The most frames that wait to be decoded: more, and what reads them is
/// too slow, or gone.
const MOST: usize = 60;

/// A frame: whether it stands alone, or is made of the one before, and how it
/// is to be shown.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    pub key: bool,
    pub data: Vec<u8>,
    pub pose: Pose,
}

/// How a frame is to be shown: turned so many degrees clockwise, 0, 90, 180 or
/// 270, and then left for right, as in a mirror; and whether the camera that saw
/// it is on the phone's back. A line of this crate's says nothing of that: all
/// of them are upright.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pose {
    pub turned: u16,
    pub mirrored: bool,
    pub back: bool,
}

/// What a line's frames are coded as.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Coding {
    /// VP8, as large and as often as whoever makes them finds best.
    #[default]
    Vp8,
    /// H.264, its units each after a start code, as the two agreed on it.
    H264(Agreed),
}

/// What frames of H.264 the other is to have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Agreed {
    /// What its decoder is able to, as SDP's `profile-level-id`: `0xPPCCLL`.
    pub profile: u32,
    pub size: (u32, u32),
    /// How many a second.
    pub frames: u32,
    /// Whether it is told how each is to be shown: else all are to be upright.
    pub posed: bool,
}

/// What a line is asked for its pictures.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// A frame sent, of what was seen here then.
    Show(Frame, Instant),
    /// The codec here needs a frame of the other's that stands alone.
    Key,
}

/// The way to ask it.
type Asks = Box<dyn Fn(Asked) + Send + Sync>;

/// A line's pictures. Its two sides are each for a thread of their own.
#[derive(Clone)]
pub struct Picture(Arc<Shared>);

struct Shared {
    coding: Mutex<Coding>,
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
    /// None now: it is as it was when it had something to wait on.
    pub fn on_no_line() -> io::Result<Self> {
        let mut picture = Self::new(true, Coding::Vp8, Box::new(|_| {}));
        if let Some(shared) = Arc::get_mut(&mut picture.0) {
            shared.alone = true;
        }
        picture.agree(true, true);
        picture.connect(true);
        Ok(picture)
    }

    /// Pictures on a line that is not one of this crate's, their frames of that
    /// `coding`: whether this one has a camera for it (`films`), and who is
    /// asked for them (`asks`, on the threads of whoever has them); and the
    /// line's own side of them. None go nor come until the line says so.
    #[must_use]
    pub fn carried(
        films: bool,
        coding: Coding,
        asks: impl Fn(Asked) + Send + Sync + 'static,
    ) -> (Self, Carrier) {
        let picture = Self::new(films, coding, Box::new(asks));
        picture.connect(true);
        (picture.clone(), Carrier(picture))
    }

    pub(crate) fn new(films: bool, coding: Coding, asks: Asks) -> Self {
        Self(Arc::new(Shared {
            coding: Mutex::new(coding),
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

    /// What its frames are to be coded as now, and the other's are.
    #[must_use]
    pub fn coding(&self) -> Coding {
        *lock(&self.0.coding)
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
            (self.0.asks)(Asked::Show(frame, at));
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
        (self.0.asks)(Asked::Key);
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

/// A line's side of its pictures, for a line that is not one of this crate's:
/// what this crate's own does with them.
#[derive(Clone, Debug)]
pub struct Carrier(Picture);

impl Carrier {
    /// Whether this one's are sent now, and the other's taken.
    pub fn agree(&self, sent: bool, taken: bool) {
        self.0.agree(sent, taken);
    }

    /// The frames sent are to be coded so from now on, as the two agreed anew.
    pub fn code(&self, coding: Coding) {
        *lock(&self.0.0.coding) = coding;
    }

    /// The other's next `frame`, for who shows them.
    pub fn came(&self, frame: Frame) {
        if self.0.is_watched() {
            self.0.came(frame);
        }
    }

    /// The next frame sent is to stand alone, as the other asked.
    pub fn want_key(&self) {
        self.0.want_key();
    }

    /// What is sent may have so many kbit/s from now on.
    pub fn allow(&self, kbits: u32) {
        self.0.set_kbits(kbits);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    const AGREED: Agreed = Agreed { profile: 0x42_E01F, size: (480, 640), frames: 15, posed: true };

    fn frame(key: bool) -> Frame {
        Frame { key, data: vec![1, 2], pose: Pose { turned: 90, ..Pose::default() } }
    }

    #[test]
    fn a_line_of_another_s_making_has_its_frames_by_its_carrier() {
        let (asks, asked) = mpsc::channel();
        let (picture, line) =
            Picture::carried(true, Coding::H264(AGREED), move |ask| drop(asks.send(ask)));
        assert_eq!(picture.coding(), Coding::H264(AGREED));
        assert!(!picture.is_sent() && !picture.is_taken(), "not until it says so");
        let now = Instant::now();
        picture.send(frame(true), now);
        line.agree(true, true);
        assert!(picture.is_sent() && picture.is_taken());
        picture.send(frame(false), now);
        assert_eq!(asked.try_iter().collect::<Vec<_>>(), [Asked::Show(frame(false), now)]);
        line.came(frame(true));
        assert_eq!(picture.next(Duration::ZERO), Some(frame(true)));
        picture.lose();
        assert_eq!(asked.try_iter().collect::<Vec<_>>(), [Asked::Key]);
        line.allow(300);
        line.want_key();
        assert_eq!((picture.kbits(), picture.takes_key(), picture.takes_key()), (300, true, false));
        line.code(Coding::H264(Agreed { frames: 30, ..AGREED }));
        assert_ne!(picture.coding(), Coding::H264(AGREED));
    }

    #[test]
    fn none_is_kept_of_what_is_not_looked_at() {
        let (picture, line) = Picture::carried(false, Coding::H264(AGREED), |_| {});
        picture.watch(false);
        line.came(frame(true));
        picture.watch(true);
        assert_eq!(picture.next(Duration::ZERO), None);
        assert!(!picture.is_filmed(), "it has no camera");
    }
}
