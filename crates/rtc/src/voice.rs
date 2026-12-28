//! The two voices of a line, as whoever has the devices gives and takes
//! them: what the microphone hears, made fit and sent; what the other says,
//! in its time.

use std::fmt::{self, Debug, Formatter};
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use opus_pure::{Application, MAX_PACKET_BYTES, OpusEncoder};

use crate::echo::Echo;
use crate::jitter::{Jitter, Packet};
use crate::talk::{Ask, Asks};
use crate::{FRAME, RATE};

/// Bits of a voice in a second, and how many of a hundred packets lost it is
/// made to bear.
const BITRATE: i32 = 32_000;
const LOSS: i32 = 10;

/// A line's sound. Its two sides are each for a thread of their own: neither
/// waits for the network.
#[derive(Clone)]
pub struct Voice(Arc<Shared>);

struct Shared {
    own: Mutex<Own>,
    other: Mutex<Other>,
    echo: Mutex<Echo>,
    connected: AtomicBool,
    muted: AtomicBool,
    aloud: AtomicBool,
    asks: Asks,
}

/// What is said here.
struct Own {
    encoder: OpusEncoder,
    /// Less than a packet of it, until the rest is heard.
    waiting: Vec<i16>,
}

/// What the other says, by who of them it is: one who speaks from anew
/// begins anew.
struct Other {
    source: u32,
    jitter: Jitter,
}

impl Debug for Voice {
    fn fmt(&self, out: &mut Formatter<'_>) -> fmt::Result {
        let mut voice = out.debug_struct("Voice");
        voice.field("connected", &self.is_connected());
        voice.field("muted", &self.is_muted()).field("aloud", &self.is_aloud()).finish()
    }
}

impl PartialEq for Voice {
    /// Whether both are the same line's.
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Voice {}

impl Voice {
    /// A voice on no line, as if it were connected, for the tests of who has
    /// the devices: nobody hears it, and it says nothing.
    ///
    /// # Errors
    ///
    /// When the codec does not start.
    pub fn on_no_line() -> io::Result<Self> {
        let asks = Asks::new()?.1;
        let voice = Self::new(asks).map_err(io::Error::other)?;
        voice.connect(true);
        Ok(voice)
    }

    pub(crate) fn new(asks: Asks) -> opus_pure::Result<Self> {
        let mut encoder = OpusEncoder::new(RATE as i32, 1, Application::Voip)?;
        (encoder.bitrate_bps, encoder.use_inband_fec) = (BITRATE, true);
        encoder.packet_loss_perc = LOSS;
        Ok(Self(Arc::new(Shared {
            own: Mutex::new(Own { encoder, waiting: Vec::with_capacity(FRAME) }),
            other: Mutex::new(Other { source: 0, jitter: Jitter::new()? }),
            echo: Mutex::new(Echo::new()),
            connected: AtomicBool::default(),
            muted: AtomicBool::default(),
            aloud: AtomicBool::default(),
            asks,
        })))
    }

    /// What the microphone heard: [`RATE`] samples a second of one channel,
    /// best [`FRAME`] at a time.
    pub fn hear(&self, samples: &[i16]) {
        if !self.is_connected() {
            return;
        }
        let mut own = lock(&self.0.own);
        own.waiting.extend_from_slice(samples);
        while own.waiting.len() >= FRAME {
            let mut frame: Vec<i16> = own.waiting.drain(..FRAME).collect();
            lock(&self.0.echo).heard(&mut frame);
            // The other's line stays as it is: it hears nothing.
            if self.is_muted() {
                frame.fill(0);
            }
            let mut packet = [0; MAX_PACKET_BYTES];
            if let Ok(length) = own.encoder.encode_s16(&frame, FRAME, &mut packet) {
                self.0.asks.tell(Ask::Say(packet[..length].into()));
            }
        }
    }

    /// `into` filled with what the other says now, to be played at once;
    /// best [`FRAME`] at a time.
    pub fn play(&self, into: &mut [i16]) {
        lock(&self.0.other).jitter.play(into);
        lock(&self.0.echo).said(into);
    }

    /// Whether the voices go: until then the devices need not be on.
    #[must_use]
    pub fn is_connected(&self) -> bool {
        self.0.connected.load(Ordering::Relaxed)
    }

    pub(crate) fn connect(&self, connected: bool) {
        self.0.connected.store(connected, Ordering::Relaxed);
    }

    /// Whether the other hears nothing of here.
    #[must_use]
    pub fn is_muted(&self) -> bool {
        self.0.muted.load(Ordering::Relaxed)
    }

    pub fn mute(&self, muted: bool) {
        self.0.muted.store(muted, Ordering::Relaxed);
    }

    /// Whether the other is heard by all around, and not at the ear.
    #[must_use]
    pub fn is_aloud(&self) -> bool {
        self.0.aloud.load(Ordering::Relaxed)
    }

    pub fn speak_aloud(&self, aloud: bool) {
        self.0.aloud.store(aloud, Ordering::Relaxed);
    }

    /// A packet of the other's came, from `source` of theirs.
    pub(crate) fn came(&self, source: u32, packet: Packet, now: Instant) {
        let mut other = lock(&self.0.other);
        if other.source != source
            && let Ok(jitter) = Jitter::new()
        {
            *other = Other { source, jitter };
        }
        other.jitter.push(packet, now);
    }

    /// How many of the other's packets were lost lately, of a thousand.
    pub(crate) fn lost(&self) -> u32 {
        lock(&self.0.other).jitter.lost()
    }
}

/// `it`, though a thread died with it: a voice is whole at any moment.
pub fn lock<T>(it: &Mutex<T>) -> MutexGuard<'_, T> {
    it.lock().unwrap_or_else(PoisonError::into_inner)
}
