//! Pictures that move, drawn by the phone while they are seen: a sticker's
//! drawing (Lottie), a GIF, a WebP. The app is not updated for their frames.
//!
//! ```ignore
//! let picture = moving::play(&bytes, 320, Manner::Ever)?;
//! // In the view: Node::new("img").attr("src", picture)
//! // Once it is not shown any more:
//! moving::stop(picture);
//! ```

pub use crate::bek::phone::moving::{Manner, play, stop};
