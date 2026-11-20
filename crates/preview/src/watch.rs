//! The app's component watched for a new build. A build writes the file
//! over some time, so a change is taken once the file has stayed the same
//! for one look: never half of it.

use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

/// What tells one build of a file from another: when it changed, and its
/// size.
type Stamp = (SystemTime, u64);

pub struct Watch {
    path: PathBuf,
    /// The build the app was started from.
    taken: Option<Stamp>,
    /// A newer one seen at the last look, not yet taken.
    seen: Option<Stamp>,
}

impl Watch {
    /// The file watched from now: as it is now is what was taken.
    #[must_use]
    pub fn new(path: PathBuf) -> Self {
        let taken = stamp(&path);
        Self { path, taken, seen: None }
    }

    /// Looks at the file again: whether a new build is there, whole.
    pub fn changed(&mut self) -> bool {
        let now = stamp(&self.path);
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
}

fn stamp(path: &PathBuf) -> Option<Stamp> {
    let metadata = fs::metadata(path).ok()?;
    Some((metadata.modified().ok()?, metadata.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_build_is_taken_once_it_stays_the_same_for_a_look() {
        let folder = std::env::temp_dir().join(format!("bek-preview-watch-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join("app.wasm");
        fs::write(&file, b"one").unwrap();
        let mut watch = Watch::new(file.clone());
        assert!(!watch.changed());
        fs::write(&file, b"two, longer").unwrap();
        assert!(!watch.changed(), "the build may not be whole yet");
        assert!(watch.changed());
        assert!(!watch.changed());
        fs::remove_dir_all(folder).unwrap();
    }
}
