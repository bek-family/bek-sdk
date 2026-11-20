//! An app's own small store of strings by key (`storage-get`, `-set`, …).
//! An app whose manifest needs `storage` keeps it in its data folder, a
//! file a key, each written beside itself and made durable before it is
//! renamed over the old one: a power cut leaves the old value or the new
//! one, never half of it. Any other app's lasts only while it runs, in
//! memory. Either holds 1 MiB, keys and values together.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

/// The most a key may be: past it, `storage-set` refuses.
const MAX_KEY: usize = 128;
/// The most an app's store holds, its keys and values together: 1 MiB.
const MAX_STORED: usize = 1 << 20;

/// The store of one app: kept in a folder of its own, or in memory.
pub enum Storage {
    Kept(PathBuf),
    Memory(BTreeMap<String, String>),
}

impl Storage {
    /// The store in `folder` when the app needs `storage`, else in memory.
    #[must_use]
    pub fn new(folder: PathBuf, kept: bool) -> Self {
        if kept { Self::Kept(folder) } else { Self::Memory(BTreeMap::new()) }
    }

    #[must_use]
    pub fn get(&self, key: &str) -> Option<String> {
        match self {
            Self::Kept(folder) => fs::read_to_string(path(folder, key)).ok(),
            Self::Memory(values) => values.get(key).cloned(),
        }
    }

    /// Keeps `value` under `key`; why not, in words, when it cannot.
    pub fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        if key.is_empty() || key.len() > MAX_KEY {
            return Err(format!("a key is 1 to {MAX_KEY} bytes"));
        }
        let before = self.get(key).map_or(0, |old| key.len() + old.len());
        if self.stored() - before + key.len() + value.len() > MAX_STORED {
            return Err(format!("an app stores at most {MAX_STORED} bytes"));
        }
        match self {
            Self::Kept(folder) => write(folder, key, value).map_err(|error| error.to_string()),
            Self::Memory(values) => {
                values.insert(key.to_owned(), value.to_owned());
                Ok(())
            }
        }
    }

    pub fn remove(&mut self, key: &str) {
        match self {
            Self::Kept(folder) => {
                if fs::remove_file(path(folder, key)).is_ok() {
                    let _ = sync(folder);
                }
            }
            Self::Memory(values) => _ = values.remove(key),
        }
    }

    /// Every key kept, in order.
    #[must_use]
    pub fn keys(&self) -> Vec<String> {
        match self {
            Self::Kept(folder) => {
                let Ok(entries) = fs::read_dir(folder) else {
                    return Vec::new();
                };
                let mut keys: Vec<String> = entries
                    .filter_map(|entry| decode(&entry.ok()?.file_name().to_string_lossy()))
                    .collect();
                keys.sort();
                keys
            }
            Self::Memory(values) => values.keys().cloned().collect(),
        }
    }

    /// How much it holds, its keys and values together.
    fn stored(&self) -> usize {
        let keys = self.keys();
        keys.iter().map(|key| key.len() + self.get(key).map_or(0, |value| value.len())).sum()
    }
}

/// Written to a file beside it first, synced, then renamed over it, and
/// the folder synced.
fn write(folder: &Path, key: &str, value: &str) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let path = path(folder, key);
    let fresh = path.with_extension("new");
    let mut file = File::create(&fresh)?;
    file.write_all(value.as_bytes())?;
    file.sync_all()?;
    fs::rename(fresh, path)?;
    sync(folder)
}

/// A folder's entries made durable: a file made, renamed or removed in it.
fn sync(folder: &Path) -> io::Result<()> {
    File::open(folder)?.sync_all()
}

fn path(folder: &Path, key: &str) -> PathBuf {
    folder.join(encode(key))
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

    fn kept(name: &str) -> Storage {
        let folder =
            std::env::temp_dir().join(format!("bek-storage-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        Storage::new(folder, true)
    }

    #[test]
    fn a_value_kept_is_read_back_and_removed() {
        for mut storage in [kept("kept"), Storage::new(PathBuf::new(), false)] {
            storage.set("notes/../x", "milk").unwrap();
            assert_eq!(storage.get("notes/../x").as_deref(), Some("milk"));
            assert_eq!(storage.keys(), ["notes/../x"]);
            storage.remove("notes/../x");
            assert_eq!(storage.get("notes/../x"), None);
            assert_eq!(storage.keys(), Vec::<String>::new());
        }
    }

    #[test]
    fn a_kept_store_outlasts_the_app_and_one_in_memory_does_not() {
        let mut storage = kept("outlasts");
        storage.set("count", "3").unwrap();
        let Storage::Kept(folder) = &storage else { unreachable!() };
        assert_eq!(Storage::new(folder.clone(), true).get("count").as_deref(), Some("3"));
        assert!(!folder.join(format!("{}.new", encode("count"))).exists());
        let mut memory = Storage::new(folder.join("memory"), false);
        memory.set("count", "3").unwrap();
        assert!(!folder.join("memory").exists(), "nothing written");
    }

    #[test]
    fn keys_too_long_or_empty_are_refused() {
        let mut storage = kept("refused");
        assert!(storage.set("", "x").is_err());
        assert!(storage.set(&"k".repeat(MAX_KEY + 1), "x").is_err());
    }

    #[test]
    fn a_store_holds_a_mebibyte_its_keys_and_values_together() {
        let mut storage = Storage::new(PathBuf::new(), false);
        let half = "x".repeat(MAX_STORED / 2);
        storage.set("a", &half).unwrap();
        assert!(storage.set("b", &half).is_err(), "the keys make it more");
        storage.set("a", &half[1..]).unwrap();
        storage.set("b", &half[1..]).unwrap();
        storage.set("b", &half[2..]).unwrap();
    }

    #[test]
    fn a_key_survives_its_file_name() {
        assert_eq!(decode(&encode("Ünïcode key")).as_deref(), Some("Ünïcode key"));
        assert_eq!(decode("not hex"), None);
    }
}
