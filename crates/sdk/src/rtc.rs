//! Calls to another device, by an app's own server (WebRTC): a line offered
//! or taken, what the two tell each other carried by the app, and the phone
//! ringing for one who calls. For an app whose manifest needs `calls` and
//! `microphone`, and `camera` for one that shows what is here.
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
//!
//! A line offered or taken with pictures ([`offer_with_pictures`],
//! [`answer_with_pictures`]) has two images for the page, which the phone
//! keeps up to date: the other's ([`other_picture`]), once it came, and what
//! the phone's own camera sees ([`own_picture`]).
//!
//! ```ignore
//! let theirs = rtc::other_picture(line).map(|image| picture(image).class("theirs"));
//! let own = rtc::own_picture(line).map(|image| picture(image).class("own"));
//! ```

pub use crate::bek::phone::rtc::{
    Event, Pictures, Servers, State, aloud, answer, answer_with_pictures, answered, candidate,
    choice, close, film, film_front, heard, mute, muted, offer, offer_with_pictures, other_picture,
    own_picture, quality, quiet, ring, speaker,
};

/// How good a line is.
pub type Quality = crate::bek::phone::rtc::Measure;
