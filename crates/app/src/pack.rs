//! A built app signed by its publisher, as the Store takes it: the package
//! with its publisher's signature after it (bek-host's ADR-1), as
//! `target/bek/<name>-<version>.wasm`. A publisher's key is a file of 64
//! hexadecimal digits, its secret: who has it publishes as them.

use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use package::Key;

use crate::build::Built;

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
}
