//! An app's own small store of strings by key (`storage-get`, `-set`, …).
//! An app whose manifest needs `storage` keeps it in its data folder, a
//! file a key, each written beside itself and made durable before it is
//! renamed over the old one: a power cut leaves the old value or the new
//! one, never half of it. Its values are read once, as it starts, and held;
//! what it sets is written by one thread for every app, in the order it
//! was set, so that an app's update (a note kept as it is typed) does not
//! wait for the disk; [`flush`] returns once all of it is written, before
//! the phone sleeps or restarts. Any other app's store lasts only while it
//! runs, in memory, and holds 1 MiB, keys and values together; a kept one
//! holds 16 MiB, for what a person gathers over years: their messages.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, OnceLock, PoisonError};

/// The most a key may be: past it, `storage-set` refuses.
const MAX_KEY: usize = 128;
/// The most an app's store holds, its keys and values together: kept, 16
/// MiB; in memory, 1 MiB.
const MAX_KEPT: usize = 16 << 20;
const MAX_STORED: usize = 1 << 20;

/// The store of one app: kept in a folder of its own, its values held as
/// they are there; or in memory.
pub enum Storage {
    Kept { folder: PathBuf, values: BTreeMap<String, String> },
    Memory(BTreeMap<String, String>),
}

impl Storage {
    /// The store in `folder` when the app needs `storage`, its values read
    /// from there; else in memory.
    #[must_use]
    pub fn new(folder: PathBuf, kept: bool) -> Self {
        if !kept {
            return Self::Memory(BTreeMap::new());
        }
        // What the app set before, if it ran a moment ago, on the disk first.
        flush();
        let values = read_all(&folder);
        Self::Kept { folder, values }
    }

    fn values(&self) -> &BTreeMap<String, String> {
        match self {
            Self::Kept { values, .. } | Self::Memory(values) => values,
        }
    }

    #[must_use]
    pub fn get(&self, key: &str) -> Option<String> {
        self.values().get(key).cloned()
    }

    /// Keeps `value` under `key`; why not, in words, when it cannot.
    pub fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        if key.is_empty() || key.len() > MAX_KEY {
            return Err(format!("a key is 1 to {MAX_KEY} bytes"));
        }
        let before = self.get(key).map_or(0, |old| key.len() + old.len());
        let most = self.most();
        if self.stored() - before + key.len() + value.len() > most {
            return Err(format!("an app stores at most {most} bytes"));
        }
        match self {
            Self::Kept { folder, values } => {
                values.insert(key.to_owned(), value.to_owned());
                give(Job::Write(path(folder, key), Some(value.to_owned())));
            }
            Self::Memory(values) => _ = values.insert(key.to_owned(), value.to_owned()),
        }
        Ok(())
    }

    pub fn remove(&mut self, key: &str) {
        match self {
            Self::Kept { folder, values } => {
                if values.remove(key).is_some() {
                    give(Job::Write(path(folder, key), None));
                }
            }
            Self::Memory(values) => _ = values.remove(key),
        }
    }

    /// Every key kept, in order.
    #[must_use]
    pub fn keys(&self) -> Vec<String> {
        self.values().keys().cloned().collect()
    }

    /// The most it may hold.
    fn most(&self) -> usize {
        match self {
            Self::Kept { .. } => MAX_KEPT,
            Self::Memory(_) => MAX_STORED,
        }
    }

    /// How much it holds, its keys and values together.
    fn stored(&self) -> usize {
        self.values().iter().map(|(key, value)| key.len() + value.len()).sum()
    }
}

/// The values kept in `folder`, by their keys.
fn read_all(folder: &Path) -> BTreeMap<String, String> {
    let Ok(entries) = fs::read_dir(folder) else {
        return BTreeMap::new();
    };
    entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let key = decode(&entry.file_name().to_string_lossy())?;
            Some((key, fs::read_to_string(entry.path()).ok()?))
        })
        .collect()
}

/// What the writer is given: a value to write to its file, or the file to
/// remove (none); or to say when all given before it is written.
enum Job {
    Write(PathBuf, Option<String>),
    Flush(Sender<()>),
}

/// The writer's way in, its thread started the first time; none when it
/// could not start, every job then done where it is given.
fn writer() -> Option<&'static Mutex<Sender<Job>>> {
    static WRITER: OnceLock<Option<Mutex<Sender<Job>>>> = OnceLock::new();
    WRITER
        .get_or_init(|| {
            let (jobs, given) = channel::<Job>();
            let started = std::thread::Builder::new()
                .name("app-storage".to_owned())
                .spawn(move || given.into_iter().for_each(run));
            started.ok().map(|_| Mutex::new(jobs))
        })
        .as_ref()
}

fn give(job: Job) {
    let job = match writer() {
        Some(jobs) => match jobs.lock().unwrap_or_else(PoisonError::into_inner).send(job) {
            Ok(()) => return,
            Err(not_sent) => not_sent.0,
        },
        None => job,
    };
    run(job);
}

/// `job` done: its file written or removed durably, or a flush answered.
/// A file that cannot be written is said on the console: the app has its
/// value until it ends.
fn run(job: Job) {
    match job {
        Job::Write(path, Some(value)) => {
            if let Err(error) = write(&path, &value) {
                eprintln!("an app's store: cannot write {}: {error}", path.display());
            }
        }
        Job::Write(path, None) => {
            if fs::remove_file(&path).is_ok()
                && let Some(folder) = path.parent()
            {
                let _ = sync(folder);
            }
        }
        Job::Flush(done) => _ = done.send(()),
    }
}

/// Returns once everything every app set in its store is written.
pub fn flush() {
    let (done, wait) = channel();
    give(Job::Flush(done));
    let _ = wait.recv();
}

/// Written to a file beside `path` first, synced, then renamed over it,
/// and its folder synced.
fn write(path: &Path, value: &str) -> io::Result<()> {
    let folder = path.parent().ok_or_else(|| io::Error::other("no folder"))?;
    fs::create_dir_all(folder)?;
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
            flush();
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
        storage.set("gone", "x").unwrap();
        storage.remove("gone");
        flush();
        let Storage::Kept { folder, .. } = &storage else { unreachable!() };
        let again = Storage::new(folder.clone(), true);
        assert_eq!(again.get("count").as_deref(), Some("3"));
        assert_eq!(again.keys(), ["count"]);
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
    fn a_store_holds_so_much_its_keys_and_values_together() {
        for mut storage in [kept("full"), Storage::new(PathBuf::new(), false)] {
            let half = "x".repeat(storage.most() / 2);
            storage.set("a", &half).unwrap();
            assert!(storage.set("b", &half).is_err(), "the keys make it more");
            storage.set("a", &half[1..]).unwrap();
            storage.set("b", &half[1..]).unwrap();
            storage.set("b", &half[2..]).unwrap();
        }
    }

    #[test]
    fn a_key_survives_its_file_name() {
        assert_eq!(decode(&encode("Ünïcode key")).as_deref(), Some("Ünïcode key"));
        assert_eq!(decode("not hex"), None);
    }
}
