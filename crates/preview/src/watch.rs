//! The app watched for a change: its component, for a new build; and the
//! files of its folder's `ui/` and `i18n/`, its look, its markup and its
//! words, which show without a new build. A build writes the file over
//! some time, so a change is taken once everything has stayed the same for
//! one look: never half of it.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// What tells one state of the files from another: each file's path, when
/// it changed, and its size.
type Stamp = Vec<(PathBuf, SystemTime, u64)>;

pub struct Watch {
    component: PathBuf,
    folders: Vec<PathBuf>,
    /// The state the app was started from.
    taken: Option<Stamp>,
    /// A newer one seen at the last look, not yet taken.
    seen: Option<Stamp>,
}

impl Watch {
    /// `component` and the files under `folders` watched from now: as they
    /// are now is what was taken.
    #[must_use]
    pub fn new(component: PathBuf, folders: Vec<PathBuf>) -> Self {
        let mut watch = Self { component, folders, taken: None, seen: None };
        watch.taken = watch.stamp();
        watch
    }

    /// Looks again: whether something changed, and is whole.
    pub fn changed(&mut self) -> bool {
        let now = self.stamp();
        if now.is_none() || now == self.taken {
            self.seen = None;
            return false;
        }
        if now == self.seen {
            self.taken = now;
            self.seen = None;
            return true;
        }
        self.seen = now;
        false
    }

    /// The files as they are; none while there is no component.
    fn stamp(&self) -> Option<Stamp> {
        let mut stamp = vec![stamp_of(&self.component)?];
        for folder in &self.folders {
            gather(folder, &mut stamp);
        }
        Some(stamp)
    }
}

/// The files under `folder`, into `stamp`, in order.
fn gather(folder: &Path, stamp: &mut Stamp) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|entry| Some(entry.ok()?.path())).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            gather(&path, stamp);
        } else if let Some(file) = stamp_of(&path) {
            stamp.push(file);
        }
    }
}

fn stamp_of(path: &Path) -> Option<(PathBuf, SystemTime, u64)> {
    let metadata = fs::metadata(path).ok()?;
    Some((path.to_owned(), metadata.modified().ok()?, metadata.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_taken_once_it_stays_the_same_for_a_look() {
        let folder = std::env::temp_dir().join(format!("bek-preview-watch-{}", std::process::id()));
        fs::create_dir_all(folder.join("ui")).unwrap();
        let file = folder.join("app.wasm");
        fs::write(&file, b"one").unwrap();
        let mut watch = Watch::new(file.clone(), vec![folder.join("ui")]);
        assert!(!watch.changed());
        fs::write(&file, b"two, longer").unwrap();
        assert!(!watch.changed(), "the build may not be whole yet");
        assert!(watch.changed());
        assert!(!watch.changed());
        fs::write(folder.join("ui/main.html"), b"<x-page/>").unwrap();
        assert!(!watch.changed());
        assert!(watch.changed(), "a new file of the app's look");
        fs::remove_dir_all(folder).unwrap();
    }
}
