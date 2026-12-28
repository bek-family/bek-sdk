//! A newer system than the phone's, as Settings is told of it: how much of
//! it came, and what is new in it.

use crate::bindings::bek::phone::system as wit;

pub use wit::UpdateStage;

/// One of what is new in it: a picture of Material Symbols, a name, and a
/// line under it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateNews {
    pub icon: String,
    pub title: String,
    pub text: String,
}

/// A newer system than the phone's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewerSystem {
    pub version: String,
    /// In bytes: the whole of it, and how much of it came.
    pub size: u64,
    pub got: u64,
    pub stage: UpdateStage,
    /// The day it came out, `2026-12-25`, and what is new in it, in the
    /// phone's language: empty for not said.
    pub released: String,
    pub news: Vec<UpdateNews>,
}

impl From<NewerSystem> for wit::NewerSystem {
    fn from(newer: NewerSystem) -> Self {
        let NewerSystem { version, size, got, stage, released, news } = newer;
        let one = |UpdateNews { icon, title, text }| wit::UpdateNews { icon, title, text };
        let news = news.into_iter().map(one).collect();
        Self { version, size, got, stage, released, news }
    }
}
