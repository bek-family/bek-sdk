//! The app's own files (`resources`): its markup, its style and its
//! translations, as its package carries them; or, in the preview, as its
//! folder has them now, so that a change shows without a new build. Only
//! those of the folders a package carries (`ui/`, `i18n/`) are given.

use std::fs;
use std::path::PathBuf;

use package::resources::{self, FOLDERS, Resources};

use crate::bindings::bek::phone::resources as wit;
use crate::state::AppState;

/// Where the app's own files are: in its package, or in its folder, read
/// as they are asked for.
#[derive(Debug)]
pub enum OwnFiles {
    Packed(Resources),
    Folder(PathBuf),
}

impl Default for OwnFiles {
    fn default() -> Self {
        Self::Packed(Resources::new())
    }
}

impl OwnFiles {
    /// The text of the file at `path` in the app's folder, if it has one
    /// there that a package carries.
    #[must_use]
    pub fn get(&self, path: &str) -> Option<String> {
        let named = resources::within(path)?;
        let first = named.components().next()?.as_os_str().to_str()?;
        if !FOLDERS.contains(&first) {
            return None;
        }
        match self {
            Self::Packed(files) => files.get(path).cloned(),
            Self::Folder(folder) => fs::read_to_string(folder.join(named)).ok(),
        }
    }
}

impl wit::Host for AppState {
    fn get(&mut self, path: String) -> wasmtime::Result<Option<String>> {
        Ok(self.own.get(&path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_files_a_package_carries_are_given() {
        let mut files = Resources::new();
        files.insert("ui/main.html".to_owned(), "<x-page/>".to_owned());
        files.insert("src/lib.rs".to_owned(), "secret".to_owned());
        let packed = OwnFiles::Packed(files);
        assert_eq!(packed.get("ui/main.html").as_deref(), Some("<x-page/>"));
        assert_eq!(packed.get("src/lib.rs"), None);
        assert_eq!(packed.get("ui/../src/lib.rs"), None);
        let folder = std::env::temp_dir().join(format!("bek-own-{}", std::process::id()));
        fs::create_dir_all(folder.join("i18n")).unwrap();
        fs::write(folder.join("i18n/uz.ftl"), "hello = Salom").unwrap();
        fs::write(folder.join("manifest.toml"), "name = 'x'").unwrap();
        let read = OwnFiles::Folder(folder);
        assert_eq!(read.get("i18n/uz.ftl").as_deref(), Some("hello = Salom"));
        assert_eq!(read.get("manifest.toml"), None);
    }
}
