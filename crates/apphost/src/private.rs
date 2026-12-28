//! An app's own files, which it keeps for itself: a messenger's pictures, a
//! recording not sent yet. They are in its data folder beside its store, so
//! they go with it, and no other app reaches them, nor does a person among
//! the shared files. A path of theirs begins with `~/`, wherever an app
//! names a file; what comes after is names alone, as a shared file's path
//! is. Only for an app whose manifest needs `storage`.

use std::fs;
use std::path::{Path, PathBuf};

use crate::files::is_named;

/// What a path of an app's own files begins with, before its first `/`.
const OWN: char = '~';
/// The most an app's own files hold, all told: 1 GiB.
const MOST: u64 = 1 << 30;

/// The folder an app whose store is in `data` keeps its own files in: what a
/// path of theirs is in, without its `~/`.
#[must_use]
pub fn own_folder(data: &Path) -> PathBuf {
    data.join("files")
}

/// What `path` names among an app's own files, without its `~/`; none for a
/// shared file's.
#[must_use]
pub fn own_path(path: &str) -> Option<&str> {
    let rest = path.strip_prefix(OWN)?;
    if rest.is_empty() { Some(rest) } else { rest.strip_prefix('/') }
}

/// One app's own files: their folder, if it has any, and how much they hold,
/// once that was measured.
#[derive(Debug, Default)]
pub struct Private {
    folder: Option<PathBuf>,
    held: Option<u64>,
}

impl Private {
    /// Those of an app whose store is in `data`.
    #[must_use]
    pub fn new(data: &Path) -> Self {
        Self { folder: Some(own_folder(data)), held: None }
    }

    /// Where `path`, without its `~/`, is on the phone: none for an app that
    /// has no files of its own, or a path not made of names alone.
    pub(crate) fn at(&self, path: &str) -> Option<PathBuf> {
        let folder = self.folder.as_ref()?;
        is_named(path).then(|| folder.join(path))
    }

    /// How many bytes more they may hold.
    pub(crate) fn room(&mut self) -> u64 {
        let folder = self.folder.as_deref();
        let held = *self.held.get_or_insert_with(|| folder.map_or(0, size_of));
        MOST.saturating_sub(held)
    }

    /// `bytes` about to be written in the place of `gone`: whether there is
    /// room for them. Their folder is there then.
    pub(crate) fn takes(&mut self, bytes: u64, gone: u64) -> bool {
        let fits = bytes <= self.room().saturating_add(gone);
        let made = self.folder.as_ref().is_some_and(|folder| fs::create_dir_all(folder).is_ok());
        if fits && made {
            self.held = self.held.map(|held| (held + bytes).saturating_sub(gone));
        }
        fits && made
    }

    /// They changed otherwise: measured again before the next is written.
    pub(crate) fn changed(&mut self) {
        self.held = None;
    }
}

/// How much what is in `folder` holds, in the folders within it too.
fn size_of(folder: &Path) -> u64 {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let size = |entry: fs::DirEntry| match entry.metadata() {
        Ok(meta) if meta.is_dir() => size_of(&entry.path()),
        Ok(meta) => meta.len(),
        Err(_) => 0,
    };
    entries.map(size).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_of_ones_own_files_is_told_from_a_shared_ones() {
        assert_eq!(own_path("~/media/a.jpg"), Some("media/a.jpg"));
        assert_eq!((own_path("~/"), own_path("~")), (Some(""), Some("")));
        assert_eq!((own_path("Pictures/a.jpg"), own_path("~media/a.jpg")), (None, None));
    }

    #[test]
    fn they_are_reached_by_names_alone_and_hold_so_much() {
        let data = std::env::temp_dir().join(format!("bek-private-{}", std::process::id()));
        let mut own = Private::new(&data);
        assert_eq!(own.at("media/a.jpg"), Some(data.join("files/media/a.jpg")));
        for outside in ["../account", "/etc/passwd", "media/../../account", ".hidden"] {
            assert_eq!(own.at(outside), None, "{outside}");
        }
        assert_eq!(Private::default().at("a.jpg"), None);
        assert!(own.takes(MOST - 1, 0) && own.at("").unwrap().is_dir());
        assert!(!own.takes(2, 0) && own.takes(2, 1) && !own.takes(1, 0));
        fs::write(data.join("files/a"), b"four").unwrap();
        own.changed();
        assert_eq!(own.room(), MOST - 4);
        fs::remove_dir_all(data).unwrap();
    }
}
