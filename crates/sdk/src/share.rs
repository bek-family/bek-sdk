//! What the app hands to another as the person says (`share`): the phone's own
//! sheet shows it, and asks which app is to have it. Whether there was
//! anything to ask about.

use crate::bek::phone::share::{Content, File, offer};

/// `words` shared.
pub fn words(words: impl Into<String>) -> bool {
    offer(&Content { words: Some(words.into()), files: Vec::new() })
}

/// The files at `paths`, shared ones or the app's own (`~/…`), each under the
/// name it has there; a hundred at most.
pub fn files(paths: impl IntoIterator<Item = String>) -> bool {
    let files = paths.into_iter().map(|path| File { path, name: String::new() });
    offer(&Content { words: None, files: files.collect() })
}

/// The file at `path` shared under the name `name`.
pub fn file_as(path: impl Into<String>, name: impl Into<String>) -> bool {
    let file = File { path: path.into(), name: name.into() };
    offer(&Content { words: None, files: vec![file] })
}
