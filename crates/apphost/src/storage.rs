//! An app's own small store of strings by key (`storage-get`, `-set`, …),
//! kept in its data folder, a file a key, so that a write is one file's.

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::PathBuf;

/// The most a key may be: past it, `storage-set` refuses.
const MAX_KEY: usize = 128;
/// The most a value may be: 1 MiB.
const MAX_VALUE: usize = 1 << 20;

/// The store of one app, in a folder of its own.
pub struct Storage {
    folder: PathBuf,
}

impl Storage {
    #[must_use]
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    #[must_use]
    pub fn get(&self, key: &str) -> Option<String> {
        fs::read_to_string(self.path(key)).ok()
    }

    /// Keeps `value` under `key`; why not, in words, when it cannot.
    pub fn set(&self, key: &str, value: &str) -> Result<(), String> {
        if key.is_empty() || key.len() > MAX_KEY {
            return Err(format!("a key is 1 to {MAX_KEY} bytes"));
        }
        if value.len() > MAX_VALUE {
            return Err(format!("a value is at most {MAX_VALUE} bytes"));
        }
        self.write(key, value).map_err(|error| error.to_string())
    }

    pub fn remove(&self, key: &str) {
        let _ = fs::remove_file(self.path(key));
    }

    /// Every key kept, in order.
    #[must_use]
    pub fn keys(&self) -> Vec<String> {
        let Ok(entries) = fs::read_dir(&self.folder) else {
            return Vec::new();
        };
        let mut keys: Vec<String> = entries
            .filter_map(|entry| decode(&entry.ok()?.file_name().to_string_lossy()))
            .collect();
        keys.sort();
        keys
    }

    /// Written to a file beside it first, then renamed over it: a power cut
    /// leaves the old value or the new one, never half of it.
    fn write(&self, key: &str, value: &str) -> io::Result<()> {
        fs::create_dir_all(&self.folder)?;
        let path = self.path(key);
        let fresh = path.with_extension("new");
        fs::write(&fresh, value)?;
        fs::rename(fresh, path)
    }

    fn path(&self, key: &str) -> PathBuf {
        self.folder.join(encode(key))
    }
}

/// A key as a file name: its bytes in hexadecimal, so that no key can name
/// a path.
fn encode(key: &str) -> String {
    key.bytes().fold(String::with_capacity(key.len() * 2), |mut name, byte| {
        let _ = write!(name, "{byte:02x}");
        name
    })
}

fn decode(name: &str) -> Option<String> {
    if !name.len().is_multiple_of(2) || !name.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let bytes: Option<Vec<u8>> = (0..name.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&name[at..at + 2], 16).ok())
        .collect();
    String::from_utf8(bytes?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn storage(name: &str) -> Storage {
        let folder =
            std::env::temp_dir().join(format!("bek-storage-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        Storage::new(folder)
    }

    #[test]
    fn a_value_kept_is_read_back_and_removed() {
        let storage = storage("kept");
        storage.set("notes/../x", "milk").unwrap();
        assert_eq!(storage.get("notes/../x").as_deref(), Some("milk"));
        assert_eq!(storage.keys(), ["notes/../x"]);
        storage.remove("notes/../x");
        assert_eq!(storage.get("notes/../x"), None);
        assert_eq!(storage.keys(), Vec::<String>::new());
    }

    #[test]
    fn keys_too_long_or_empty_are_refused() {
        let storage = storage("refused");
        assert!(storage.set("", "x").is_err());
        assert!(storage.set(&"k".repeat(MAX_KEY + 1), "x").is_err());
    }

    #[test]
    fn a_key_survives_its_file_name() {
        assert_eq!(decode(&encode("Ünïcode key")).as_deref(), Some("Ünïcode key"));
        assert_eq!(decode("not hex"), None);
    }
}
