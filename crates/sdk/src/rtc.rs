//! Voice calls to another device, by an app's own server (WebRTC): a line
//! offered or taken, what the two tell each other carried by the app, and
//! the phone ringing for one who calls. For an app whose manifest needs
//! `calls` and `microphone`.
//!
//! ```ignore
//! let line = rtc::offer(&servers)?;
//! // At each update:
//! while let Some(event) = rtc::heard(line) {
//!     match event {
//!         rtc::Event::Described(sdp) => tell_other(sdp),
//!         rtc::Event::Candidate(way) => tell_other(way),
//!         rtc::Event::State(state) => self.state = state,
//!     }
//! }
//! ```

pub use crate::bek::phone::rtc::{
    Event, Servers, State, aloud, answer, answered, candidate, choice, close, heard, mute, muted,
    offer, quality, quiet, ring, speaker,
};

/// How good a line is.
pub type Quality = crate::bek::phone::rtc::Measure;
