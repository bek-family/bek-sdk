//! A call's line from this device to another, as two browsers have it
//! between them (WebRTC): the ways to one another found (ICE), through a
//! relay (TURN) where there is no other, keys agreed on by no one but the
//! two (DTLS), and the voices carried under them (SRTP, Opus), and the
//! pictures of a line that has them (VP8). What the two tell each other
//! before that, their descriptions (SDP) and candidates, is for whoever
//! holds the line to carry; the sound's devices are theirs too, by its
//! [`Voice`], and the camera, the screen and the pictures' codec by its
//! [`Picture`]. A line has a thread of its own, which sleeps while nothing
//! comes and nothing goes.

mod echo;
mod film;
mod frames;
mod jitter;
mod line;
mod picture;
mod pipe;
mod rate;
mod relay;
mod sdp;
mod servers;
mod talk;
mod voice;
mod ways;

use std::fmt::{self, Debug, Formatter};
use std::sync::Arc;
use std::sync::atomic::AtomicU64;

pub use line::{Line, Pictures};
pub use picture::{Agreed, Asked, Carrier, Coding, Frame, Picture, Pose};
pub use rustls::ClientConfig;
pub use voice::Voice;

/// How many samples of a voice there are in a second, of one channel.
pub const RATE: u32 = 48_000;
/// How many of them a packet has: 20 ms, as sound is best given and taken.
pub const FRAME: usize = RATE as usize / 50;

/// The servers a line finds its ways by, as an app's own server names them:
/// `stun:`, `turn:` and `turns:` addresses, and who may use the relays.
#[derive(Clone, Default)]
pub struct Servers {
    pub urls: Vec<String>,
    pub username: String,
    pub credential: String,
}

impl Debug for Servers {
    /// Without the credential.
    fn fmt(&self, out: &mut Formatter<'_>) -> fmt::Result {
        out.debug_struct("Servers").field("urls", &self.urls).finish_non_exhaustive()
    }
}

/// How far a line is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    New,
    /// The ways to the other are tried.
    Connecting,
    /// The voices go, and the pictures.
    Connected,
    /// Nothing comes from the other now: it may again.
    Disconnected,
    /// There is no way to the other, or it is not who it said it is.
    Failed,
    /// It was let go of.
    Closed,
}

/// What a line has to say, in its order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Its description (SDP), for the other.
    Described(String),
    /// A way to it, for the other: `candidate:…`.
    Candidate(String),
    State(State),
}

/// How good a line is now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Quality {
    /// To the other and back, in ms.
    pub round_trip: u32,
    /// How many of the other's packets were lost lately, of a thousand.
    pub lost: u32,
    /// Whether it goes through a relay.
    pub relayed: bool,
}

/// How a line is on the network, and who is told when it has something to
/// say.
#[derive(Clone)]
pub struct Net {
    /// What a relay under TLS is trusted by.
    pub tls: Arc<ClientConfig>,
    /// The bytes it carries are counted here.
    pub carried: Arc<AtomicU64>,
    pub told: Arc<dyn Fn() + Send + Sync>,
}
