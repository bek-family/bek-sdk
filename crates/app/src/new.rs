//! A new app, from a template: its folder, named as the app, with its
//! manifest, its code, its translations in English, Uzbek and Russian, its
//! look, a test and a README, ready to build, preview, test and lint. Rust
//! apps are written with Bek UI's widgets; C apps with Bek UI's components
//! in markup, and the phone's world as wit-bindgen's C (`c`).

use std::fs;
use std::path::{Path, PathBuf};

use crate::build::Language;

/// Where the template's files go in the app's folder, and what each holds,
/// `{{name}}`, `{{title}}` and `{{sdk}}` in it.
type Template = &'static [(&'static str, &'static str)];

const RUST: Template = &[
    ("Cargo.toml", include_str!("../templates/rust/Cargo.toml.in")),
    ("clippy.toml", include_str!("../templates/rust/clippy.toml")),
    ("rustfmt.toml", include_str!("../templates/rust/rustfmt.toml")),
    (".gitignore", include_str!("../templates/rust/gitignore")),
    (".cargo/config.toml", include_str!("../templates/rust/cargo/config.toml")),
    ("manifest.toml", include_str!("../templates/rust/manifest.toml")),
    ("README.md", include_str!("../templates/rust/README.md")),
    ("src/lib.rs", include_str!("../templates/rust/src/lib.rs")),
    ("i18n/en.ftl", include_str!("../templates/rust/i18n/en.ftl")),
    ("i18n/uz.ftl", include_str!("../templates/rust/i18n/uz.ftl")),
    ("i18n/ru.ftl", include_str!("../templates/rust/i18n/ru.ftl")),
    ("ui/style.css", include_str!("../templates/rust/ui/style.css")),
    ("tests/start.toml", include_str!("../templates/rust/tests/start.toml")),
];

/// What a new app is: its name, its title, its language, and where its
/// code takes bek-sdk from: the repository, or a folder of this computer.
pub struct New<'a> {
    pub name: &'a str,
    pub title: &'a str,
    pub language: Language,
    pub sdk: Option<&'a Path>,
}

/// The app `new` made in a new folder of its name in `parent`; the folder.
///
/// # Errors
///
/// When its name is not an app's, the folder is there already, or a file
/// cannot be written.
pub fn new(parent: &Path, new: &New<'_>) -> Result<PathBuf, String> {
    package::Manifest::parse(&format!("name = '{}'\nversion = '0.1.0'", new.name))?;
    let folder = parent.join(new.name);
    if folder.exists() {
        return Err(format!("{} is there already", folder.display()));
    }
    let sdk = match new.sdk {
        Some(path) => {
            let path =
                fs::canonicalize(path).map_err(|error| format!("{}: {error}", path.display()))?;
            format!("{{ path = \"{}\" }}", path.join("crates/sdk").display())
        }
        None => "{ git = \"https://github.com/bek-family/bek-sdk\" }".to_owned(),
    };
    let template = match new.language {
        Language::Rust => RUST,
        Language::C => crate::c::TEMPLATE,
        Language::Python => return Err("no template for Python yet: write src/app.py".to_owned()),
        Language::CSharp => return Err("no template for C# yet: write a .csproj".to_owned()),
    };
    for (path, text) in template {
        let text = text.replace("{{name}}", new.name).replace("{{title}}", new.title);
        let text = text.replace("{{sdk}}", &sdk);
        let path = folder.join(path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
        }
        fs::write(&path, text).map_err(|error| format!("{}: {error}", path.display()))?;
    }
    Ok(folder)
}

/// A title from an app's name: `my-notes` is "My notes".
#[must_use]
pub fn title_of(name: &str) -> String {
    let words = name.replace('-', " ");
    let mut letters = words.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_app_has_its_names_in_its_files_and_is_made_once() {
        let parent = std::env::temp_dir().join(format!("bek-app-new-{}", std::process::id()));
        let _ = fs::remove_dir_all(&parent);
        fs::create_dir_all(&parent).unwrap();
        let new = New { name: "my-notes", title: "My notes", language: Language::Rust, sdk: None };
        let folder = super::new(&parent, &new).unwrap();
        let manifest = crate::build::manifest(&folder).unwrap();
        assert_eq!((manifest.name.as_str(), manifest.title("uz")), ("my-notes", "My notes"));
        let cargo = fs::read_to_string(folder.join("Cargo.toml")).unwrap();
        assert!(cargo.contains("name = \"my-notes\"") && cargo.contains("bek-family/bek-sdk"));
        assert!(fs::read_to_string(folder.join("i18n/uz.ftl")).unwrap().contains("My notes"));
        assert!(super::new(&parent, &new).is_err(), "made once");
        let wrong = New { name: "My Notes", ..new };
        assert!(super::new(&parent, &wrong).is_err());
    }

    #[test]
    fn a_title_is_made_of_a_name() {
        assert_eq!(title_of("my-notes"), "My notes");
        assert_eq!(title_of("clock"), "Clock");
    }
}
