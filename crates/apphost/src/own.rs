//! The app's own files (`resources`): its markup, its style and its
//! translations, as its package carries them; or, in the preview, as its
//! folder has them now, so that a change shows without a new build. Only
//! those of the folders a package carries (`ui/`, `i18n/`) are given. A
//! stylesheet is given with those it imports (`@import "chat.css";` at its
//! start) in the place of the words that import them, as one.

use std::fs;
use std::path::{Path, PathBuf};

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
        let style = Path::new(path).extension().is_some_and(|kind| kind == "css");
        if style { self.style(path, &mut vec![path.to_owned()]) } else { self.text(path) }
    }

    /// The stylesheet at `path` after those it imports, each once: `taken`
    /// are those imported already.
    fn style(&self, path: &str, taken: &mut Vec<String>) -> Option<String> {
        let text = self.text(path)?;
        let (names, own) = imports(&text);
        let folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
        let mut style = String::new();
        for name in names {
            let imported = format!("{folder}/{name}");
            if !taken.contains(&imported) {
                taken.push(imported.clone());
                style += &self.style(&imported, taken).unwrap_or_default();
            }
        }
        Some(style + own)
    }

    /// The same file as it is.
    fn text(&self, path: &str) -> Option<String> {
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

/// The files the stylesheet `text` imports at its start, and the rest of it.
fn imports(text: &str) -> (Vec<&str>, &str) {
    let (mut names, mut rest) = (Vec::new(), text);
    loop {
        let start = rest.trim_start();
        if let Some(comment) = start.strip_prefix("/*") {
            let Some((_, after)) = comment.split_once("*/") else {
                return (names, rest);
            };
            // One before the rules is theirs, not the imports'.
            if !after.trim_start().starts_with("@import") {
                return (names, rest);
            }
            rest = after;
            continue;
        }
        let Some((import, after)) =
            start.strip_prefix("@import").and_then(|import| import.split_once(';'))
        else {
            return (names, rest);
        };
        names.push(import.trim().trim_matches(['"', '\'']));
        rest = after;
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
    fn a_stylesheet_is_given_with_those_it_imports_each_once() {
        let files = [
            (
                "ui/style.css",
                "/* The look. */\n@import \"palette.css\";\n@import 'chat/all.css';\n\n/* A row. */\n.row { gap: 1px; }\n",
            ),
            ("ui/palette.css", ":root { --ch-ink: #111; }\n"),
            (
                "ui/chat/all.css",
                "@import \"bubble.css\";@import \"none.css\";.chat { gap: 2px; }\n",
            ),
            ("ui/chat/bubble.css", "@import \"all.css\";\n.bubble { gap: 3px; }\n"),
        ];
        let named = |(path, text): (&str, &str)| (path.to_owned(), text.to_owned());
        let packed = OwnFiles::Packed(files.into_iter().map(named).collect());
        let style = packed.get("ui/style.css").unwrap();
        let rules: Vec<&str> = style.lines().filter(|line| !line.is_empty()).collect();
        let expected = [
            ":root { --ch-ink: #111; }",
            ".bubble { gap: 3px; }",
            ".chat { gap: 2px; }",
            "/* A row. */",
            ".row { gap: 1px; }",
        ];
        assert_eq!(rules, expected);
        assert_eq!(imports("/* a */ .row {}").0, Vec::<&str>::new());
    }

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
