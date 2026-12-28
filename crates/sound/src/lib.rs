//! Sound as apps send it to one another, for whatever shows them (the phone,
//! the preview): what a microphone hears written as Ogg Opus, a messenger's
//! voice message (`OpusWriter`), and such a file read back (`OpusReader`);
//! and sound played quicker or slower at its own pitch (`Tempo`). All of it
//! is at Opus's own rate, [`RATE`].

mod opus;
mod tempo;

pub use opus::{OpusReader, OpusWriter};
pub use tempo::Tempo;

/// The samples of a second: a speaker's, a microphone's and Opus's.
pub const RATE: u32 = 48_000;
