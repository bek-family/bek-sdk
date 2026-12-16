//! A built app signed by its publisher, as the Store takes it: the package
//! with its publisher's signature after it (bek-host's ADR-1), as
//! `target/bek/<name>-<version>.wasm`. A publisher's key is a file of 64
//! hexadecimal digits, its secret: who has it publishes as them. And a
//! store's repository: its packages listed in `index.json`, which the
//! repository's key (a key of the same kind) signs into `index.sig`.

use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use package::Key;

use crate::build::Built;
use crate::pages;

/// `built` signed with the key in `key`; the signed package's path.
///
/// # Errors
///
/// When the key cannot be read, or the package signed or written.
pub fn pack(built: &Built, key: &Path) -> Result<PathBuf, String> {
    let key = read_key(key)?;
    let unsigned = fs::read(&built.package).map_err(|error| error.to_string())?;
    let signed = package::sign(&unsigned, &key)?;
    let manifest = &built.manifest;
    let name = format!("{}-{}.wasm", manifest.name, manifest.version);
    let path = built.package.with_file_name(name);
    fs::write(&path, signed).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(path)
}

/// A new publisher's key written to `path`, readable by its owner only;
/// the publisher's id, as the phone names them.
///
/// # Errors
///
/// When there is a file there already, or it cannot be written.
pub fn new_key(path: &Path) -> Result<String, String> {
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed).map_err(|error| error.to_string())?;
    let hex = seed.iter().fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    });
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    writeln!(file, "{hex}").map_err(|error| error.to_string())?;
    Ok(package::publisher_id(&Key::from_bytes(&seed).verifying_key().to_bytes()))
}

/// The repository in `folder` indexed: each signed package there (a
/// `.wasm` file) listed in `index.json`, by its name, signed by the key in
/// `key` into `index.sig`; with each app's page and the store's front, as
/// its folder has them (`pages/`, `front/`). The repository's key, as a phone's and a
/// browser's repository file name it (hexadecimal).
///
/// # Errors
///
/// When the key cannot be read, a package is not signed or names an app
/// another one does, a page or the front is wrong, or the index cannot be
/// written.
pub fn index(folder: &Path, key: &Path) -> Result<String, String> {
    let key = read_key(key)?;
    let mut files: Vec<PathBuf> = fs::read_dir(folder)
        .map_err(|error| format!("{}: {error}", folder.display()))?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|extension| extension == "wasm"))
        .collect();
    files.sort();
    let mut index = package::Index::default();
    for path in files {
        let file =
            path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let signed = fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        let mut entry =
            package::Entry::of(&signed, &file).map_err(|error| format!("{file}: {error}"))?;
        entry.page = pages::page(folder, &entry.manifest.name)?;
        if let Some(other) =
            index.apps.iter().find(|other| other.manifest.name == entry.manifest.name)
        {
            return Err(format!("{file} and {} are both {}", other.file, entry.manifest.name));
        }
        index.apps.push(entry);
    }
    let names: Vec<String> = index.apps.iter().map(|app| app.manifest.name.clone()).collect();
    index.front = pages::front(folder, &names)?;
    let (json, signature) = index.signed(&key)?;
    for (name, bytes) in [("index.json", json), ("index.sig", signature)] {
        let path = folder.join(name);
        fs::write(&path, bytes).map_err(|error| format!("{}: {error}", path.display()))?;
    }
    Ok(hex(&key.verifying_key().to_bytes()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    })
}

/// The key in the file at `path`.
fn read_key(path: &Path) -> Result<Key, String> {
    let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let digits = text.trim();
    let bytes: Option<Vec<u8>> = (0..digits.len())
        .step_by(2)
        .map(|at| digits.get(at..at + 2).and_then(|pair| u8::from_str_radix(pair, 16).ok()))
        .collect();
    let seed: [u8; 32] = bytes
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or(format!("{}: a key is 64 hexadecimal digits", path.display()))?;
    Ok(Key::from_bytes(&seed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_key_is_read_back_and_never_written_over() {
        let path = std::env::temp_dir().join(format!("bek-app-key-{}", std::process::id()));
        let _ = fs::remove_file(&path);
        let id = new_key(&path).unwrap();
        let key = read_key(&path).unwrap();
        assert_eq!(package::publisher_id(&key.verifying_key().to_bytes()), id);
        assert!(new_key(&path).is_err(), "a key is not written over");
        fs::write(&path, "abc").unwrap();
        assert!(read_key(&path).is_err());
    }

    #[test]
    fn a_repository_lists_its_packages_signed_and_refuses_one_app_twice() {
        let folder = std::env::temp_dir().join(format!("bek-app-index-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let (publisher, repository) = (folder.join("publisher.key"), folder.join("repository.key"));
        new_key(&publisher).unwrap();
        new_key(&repository).unwrap();
        let counter =
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/counter/target/bek/counter.wasm");
        let Ok(unsigned) = fs::read(counter) else {
            // The example is not built here: nothing to index.
            return;
        };
        let signed = package::sign(&unsigned, &read_key(&publisher).unwrap()).unwrap();
        fs::write(folder.join("counter-0.1.0.wasm"), &signed).unwrap();
        let key = index(&folder, &repository).unwrap();
        let verifying = read_key(&repository).unwrap().verifying_key();
        assert_eq!(key, hex(&verifying.to_bytes()));
        let json = fs::read(folder.join("index.json")).unwrap();
        let opened =
            package::Index::open(&json, &fs::read(folder.join("index.sig")).unwrap(), &verifying);
        assert_eq!(opened.unwrap().apps[0].file, "counter-0.1.0.wasm");
        fs::write(folder.join("counter-0.2.0.wasm"), &signed).unwrap();
        assert!(index(&folder, &repository).unwrap_err().contains("both"));
        let _ = fs::remove_dir_all(folder);
    }
}
