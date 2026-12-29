//! What an app says about itself. In its package it travels inside the
//! component, as bek-host's `bek-manifest` section (its ADR-1), with its
//! publisher's signature after it; while it is written, it is the app's
//! `manifest.toml`, its title and what it is about in each language it has
//! them in, English first:
//!
//! ```toml
//! name = "calculator"
//! version = "1.0.0"
//! needs = ["files"]
//! network = ["https://api.example.com", "https://*.r2.cloudflarestorage.com"]
//! opens = ["web"]
//! takes = ["words", "pictures"]
//!
//! [title]
//! en = "Calculator"
//! uz = "Kalkulyator"
//!
//! [about]
//! en = "Add, subtract, multiply and divide"
//! ```

use std::collections::BTreeMap;

use bek_manifest::{Permission, SignedBy, Translation};
use serde::Deserialize;

use crate::origins;

/// What a kind an app opens is packed as: a permission of this and its
/// name, which a phone that knows of no kinds passes over.
const OPENS: &str = "opens:";
/// The same of what it takes.
const TAKES: &str = "takes:";

/// A `manifest.toml`, as it is written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    name: String,
    version: String,
    #[serde(default)]
    publisher: String,
    #[serde(default)]
    needs: Vec<String>,
    #[serde(default)]
    network: Vec<String>,
    #[serde(default)]
    opens: Vec<String>,
    #[serde(default)]
    takes: Vec<String>,
    #[serde(default)]
    title: BTreeMap<String, String>,
    #[serde(default)]
    about: BTreeMap<String, String>,
}

/// An app's manifest, read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Manifest {
    /// Its name, which its files are named by: `calculator`.
    pub name: String,
    pub version: String,
    /// Who vouches for it: in a package, the publisher whose key signed it
    /// (bek-host's ADR-1); in a `manifest.toml`, what its `publisher`
    /// says.
    pub publisher: String,
    /// What it may do more than draw: `files`, `notify`, …
    pub needs: Vec<String>,
    /// The origins it may reach over the network: `https://api.example.com`,
    /// or a family of them, `https://*.r2.cloudflarestorage.com`
    /// ([`crate::lists`]).
    pub network: Vec<String>,
    /// What it can open for other apps, of [`Manifest::KINDS`].
    pub opens: Vec<String>,
    /// What it takes as another app shares it, of [`Manifest::SHARED`].
    pub takes: Vec<String>,
    /// Its title and what it is about, in each language it has them in;
    /// `""` is the default, English.
    titles: BTreeMap<String, String>,
    abouts: BTreeMap<String, String>,
}

impl Manifest {
    /// The file an app's manifest is written in, in its folder.
    pub const FILE: &str = "manifest.toml";
    /// What an app may open for others, as its `opens` says: a link to the
    /// web tapped in one of them, a message to a number to be written, and
    /// the camera the phone itself opens. Settings has the person choose
    /// among the apps that open the same.
    pub const KINDS: [&str; 3] = ["web", "messages", "camera"];
    /// What an app may take as another shares it, as its `takes` says
    /// (`share`): words, pictures, videos, or files of any kind, pictures
    /// and videos among them. The phone's sheet offers it for those.
    pub const SHARED: [&str; 4] = ["words", "pictures", "videos", "files"];

    /// A `manifest.toml` read.
    ///
    /// # Errors
    ///
    /// When it is not TOML, lacks a name or a version, has a field no
    /// manifest has, a kind in `opens` that is none of
    /// [`Manifest::KINDS`], one in `takes` that is none of
    /// [`Manifest::SHARED`] or that it has nowhere to keep, a family of
    /// servers in `network` that may be anyone's, or a name that is not
    /// lowercase letters, digits and dashes.
    pub fn parse(text: &str) -> Result<Self, String> {
        let written: Written = toml::from_str(text).map_err(|error| error.message().to_owned())?;
        let good = |character: char| character.is_ascii_lowercase() || character.is_ascii_digit();
        let name = &written.name;
        if name.is_empty() || !name.chars().all(|character| good(character) || character == '-') {
            return Err(format!("\"{name}\" is no app's name: lowercase letters, digits, -"));
        }
        if let Some(kind) = written.opens.iter().find(|kind| !Self::KINDS.contains(&kind.as_str()))
        {
            return Err(format!("\"{kind}\" is nothing an app opens: {}", Self::KINDS.join(", ")));
        }
        taken(&written)?;
        if let Some(fault) = written.network.iter().find_map(|listed| origins::fault(listed)) {
            return Err(fault);
        }
        let english = |texts: BTreeMap<String, String>| {
            let named = |(language, text): (String, String)| {
                (if language == "en" { String::new() } else { language }, text)
            };
            texts.into_iter().map(named).collect()
        };
        Ok(Self {
            name: written.name,
            version: written.version,
            publisher: written.publisher,
            needs: written.needs,
            network: written.network,
            opens: written.opens,
            takes: written.takes,
            titles: english(written.title),
            abouts: english(written.about),
        })
    }

    /// An app's manifest of no more than its name and its version.
    #[must_use]
    pub fn named(name: &str, version: &str) -> Self {
        Self { name: name.to_owned(), version: version.to_owned(), ..Self::default() }
    }

    /// Its title in `language` (`uz`), else in English, else its name.
    #[must_use]
    pub fn title(&self, language: &str) -> &str {
        localized(&self.titles, language).unwrap_or(&self.name)
    }

    /// What it is about in `language`, else in English, else nothing.
    #[must_use]
    pub fn about(&self, language: &str) -> &str {
        localized(&self.abouts, language).unwrap_or("")
    }

    /// Whether it may do `what`.
    #[must_use]
    pub fn needs(&self, what: &str) -> bool {
        self.needs.iter().any(|need| need == what)
    }

    /// Whether it can open `kind` for other apps, of [`Manifest::KINDS`].
    #[must_use]
    pub fn opens(&self, kind: &str) -> bool {
        self.opens.iter().any(|each| each == kind)
    }

    /// Whether it takes what is of `kind` as another app shares it, of
    /// [`Manifest::SHARED`]: one that takes files takes each kind of them.
    #[must_use]
    pub fn takes(&self, kind: &str) -> bool {
        let any = kind != "words" && self.takes.iter().any(|each| each == "files");
        any || self.takes.iter().any(|each| each == kind)
    }

    /// As its package's `bek-manifest` section holds it.
    #[must_use]
    pub fn packed(&self) -> bek_manifest::Manifest {
        let opens = self.opens.iter().map(|kind| [OPENS, kind].concat());
        let takes = self.takes.iter().map(|kind| [TAKES, kind].concat());
        let mut permissions: Vec<Permission> =
            self.needs.iter().cloned().chain(opens).chain(takes).map(Permission::Named).collect();
        if !self.network.is_empty() {
            permissions.push(Permission::Network { network: self.network.clone() });
        }
        let mut translations: BTreeMap<String, Translation> = BTreeMap::new();
        for (language, title) in self.titles.iter().filter(|(language, _)| !language.is_empty()) {
            translations.entry(language.clone()).or_default().display_name.clone_from(title);
        }
        for (language, about) in self.abouts.iter().filter(|(language, _)| !language.is_empty()) {
            translations.entry(language.clone()).or_default().description.clone_from(about);
        }
        bek_manifest::Manifest {
            name: self.name.clone(),
            display_name: self.titles.get("").cloned().unwrap_or_default(),
            version: self.version.clone(),
            description: self.abouts.get("").cloned().unwrap_or_default(),
            permissions,
            translations,
        }
    }

    /// What `component` says about itself in its `bek-manifest` section,
    /// its publisher the one whose signature holds over it; `None` for one
    /// nobody signed.
    ///
    /// # Errors
    ///
    /// When it has no manifest, or one that cannot be read, or a signature
    /// that does not hold: it was changed after it was signed.
    pub fn of_component(component: &[u8]) -> Result<Self, String> {
        let inspected = bek_manifest::inspect(component)?;
        let packed = inspected.manifest.ok_or("the app has no manifest")?;
        let publisher = match inspected.signed_by {
            SignedBy::Publisher(publisher) => publisher,
            SignedBy::Nobody => String::new(),
        };
        Ok(Self::unpacked(packed, publisher))
    }

    /// The manifest a package's section holds, `publisher` having signed it.
    #[must_use]
    pub fn unpacked(packed: bek_manifest::Manifest, publisher: String) -> Self {
        let named: Vec<&str> = packed.permissions.iter().filter_map(named).collect();
        let kinds = |of: &str| {
            let kinds = named.iter().filter_map(|named| named.strip_prefix(of));
            kinds.map(str::to_owned).collect()
        };
        let is_kind = |named: &str| [OPENS, TAKES].iter().any(|of| named.starts_with(of));
        let needs = named.iter().filter(|named| !is_kind(named));
        let mut manifest = Self {
            name: packed.name,
            version: packed.version,
            publisher,
            network: packed.permissions.iter().flat_map(network_of).collect(),
            opens: kinds(OPENS),
            takes: kinds(TAKES),
            needs: needs.map(|need| (*need).to_owned()).collect(),
            ..Self::default()
        };
        let texts = |default: String, of: fn(&Translation) -> &String| {
            let translated = packed
                .translations
                .iter()
                .map(|(language, translation)| (language.clone(), of(translation).clone()));
            let all = std::iter::once((String::new(), default)).chain(translated);
            all.filter(|(_, text)| !text.is_empty()).collect()
        };
        manifest.titles = texts(packed.display_name, |translation| &translation.display_name);
        manifest.abouts = texts(packed.description, |translation| &translation.description);
        manifest
    }
}

/// Whether an app may take what its manifest, as `written`, says: a file
/// shared with it is put among its own, which it has with `storage`.
fn taken(written: &Written) -> Result<(), String> {
    let shared = Manifest::SHARED;
    if let Some(kind) = written.takes.iter().find(|kind| !shared.contains(&kind.as_str())) {
        return Err(format!("\"{kind}\" is nothing an app takes: {}", shared.join(", ")));
    }
    let keeps = written.needs.iter().any(|need| need == "storage");
    match written.takes.iter().find(|kind| *kind != "words" && !keeps) {
        Some(kind) => Err(format!("it takes {kind} and has nowhere to keep them: \"storage\"")),
        None => Ok(()),
    }
}

fn named(permission: &Permission) -> Option<&str> {
    match permission {
        Permission::Named(name) => Some(name),
        Permission::Network { .. } => None,
    }
}

fn network_of(permission: &Permission) -> Vec<String> {
    match permission {
        Permission::Network { network } => network.clone(),
        Permission::Named(_) => Vec::new(),
    }
}

fn localized<'a>(texts: &'a BTreeMap<String, String>, language: &str) -> Option<&'a str> {
    texts.get(language).or_else(|| texts.get("")).map(String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CALCULATOR: &str = r#"
name = "calculator"
version = "1"
publisher = "bek"
needs = ["files", "notify"]

[title]
en = "Calculator"
uz = "Kalkulyator"

[about]
en = "Add numbers"
"#;

    #[test]
    fn a_manifest_is_read_field_by_field() {
        let manifest = Manifest::parse(CALCULATOR).unwrap();
        assert_eq!(manifest.name, "calculator");
        assert_eq!(manifest.version, "1");
        assert_eq!(manifest.publisher, "bek");
        assert!(manifest.needs("files") && manifest.needs("notify"));
        assert!(!manifest.needs("camera"));
    }

    #[test]
    fn a_manifest_packed_into_a_component_reads_back_signed() {
        let manifest = Manifest::parse(
            "name = 'calculator'\nversion = '2'\nneeds = ['files', 'notify']\n\
             network = ['https://api.example.com']\n\
             opens = ['messages', 'web']\ntakes = ['words']\n\
             title = { en = 'Calculator', uz = 'Kalkulyator' }\n\
             about = { en = 'Add numbers', ru = 'Складывает числа' }\n",
        )
        .unwrap();
        let component = b"\0asm\x0d\0\x01\0";
        let packed = bek_manifest::with_manifest(component, &manifest.packed()).unwrap();
        let key = bek_manifest::Key::from_bytes(&[7; 32]);
        let signed = bek_manifest::sign(&packed, &key).unwrap();
        let read = Manifest::of_component(&signed).unwrap();
        assert!(read.opens("web") && !read.opens("camera"));
        assert!(read.takes("words") && !read.takes("pictures"));
        assert_eq!(read.needs, ["files", "notify"], "what it opens and takes is no need");
        assert_eq!(read.publisher.len(), 26, "the publisher is the key's: {}", read.publisher);
        assert_eq!(Manifest { publisher: String::new(), ..read }, manifest);
        let mut changed = signed.clone();
        changed[9] ^= 1;
        assert!(Manifest::of_component(&changed).is_err(), "changed after it was signed");
        assert_eq!(Manifest::of_component(&packed).unwrap().publisher, "", "nobody signed it");
    }

    #[test]
    fn a_title_falls_back_to_english_then_to_the_name() {
        let manifest = Manifest::parse(CALCULATOR).unwrap();
        assert_eq!(manifest.title("uz"), "Kalkulyator");
        assert_eq!(manifest.title("ru"), "Calculator");
        assert_eq!(manifest.about("uz"), "Add numbers");
        assert_eq!(Manifest::named("clock", "1").title("en"), "clock");
    }

    #[test]
    fn an_app_that_takes_files_takes_each_kind_of_them_but_no_words() {
        let taking = |takes: &str| {
            let written = format!("name = 'a'\nversion = '1'\nneeds = ['storage']\n{takes}");
            Manifest::parse(&written).unwrap()
        };
        let any = taking("takes = ['files']");
        assert!(any.takes("pictures") && any.takes("videos") && any.takes("files"));
        assert!(!any.takes("words"));
        let pictures = taking("takes = ['pictures', 'words']");
        assert!(pictures.takes("pictures") && pictures.takes("words"));
        assert!(!pictures.takes("videos") && !pictures.takes("files"));
    }

    #[test]
    fn a_manifest_that_is_wrong_says_how() {
        assert!(Manifest::parse("name = 'clock'").unwrap_err().contains("version"));
        let unknown = Manifest::parse("name = 'clock'\nversion = '1'\ncolour = 'red'");
        assert!(unknown.unwrap_err().contains("colour"));
        let kind = Manifest::parse("name = 'clock'\nversion = '1'\nopens = ['doors']");
        assert!(kind.unwrap_err().contains("web, messages, camera"));
        let shared = Manifest::parse("name = 'clock'\nversion = '1'\ntakes = ['songs']");
        assert!(shared.unwrap_err().contains("words, pictures, videos, files"));
        let homeless = Manifest::parse("name = 'clock'\nversion = '1'\ntakes = ['videos']");
        assert!(homeless.unwrap_err().contains("\"storage\""));
        let wide = Manifest::parse("name = 'clock'\nversion = '1'\nnetwork = ['https://*']");
        assert!(wide.unwrap_err().contains("too many servers"));
        let name = Manifest::parse("name = 'My Clock'\nversion = '1'").unwrap_err();
        assert!(name.contains("no app's name"), "{name}");
    }
}
