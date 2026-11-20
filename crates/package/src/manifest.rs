//! What an app says about itself. In its package it travels inside the
//! component, as bek-host's `bek-manifest` section (its ADR-1), with its
//! publisher's signature after it; while it is written, it is a `manifest`
//! file beside the code, a `key: value` line each, as the phone's apps
//! have it:
//!
//! ```text
//! name: calculator
//! version: 1
//! title: Calculator
//! title.uz: Kalkulyator
//! about: Add, subtract, multiply and divide
//! needs: files
//! network: https://api.example.com
//! ```

use std::collections::BTreeMap;

use bek_manifest::{Permission, SignedBy, Translation};

/// An app's manifest, read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Manifest {
    /// Its name, which its files are named by: `calculator`.
    pub name: String,
    pub version: String,
    /// Who vouches for it: in a package, the publisher whose key signed it
    /// (bek-host's ADR-1); in a `manifest` file, what its `publisher` line
    /// says.
    pub publisher: String,
    /// What it may do more than draw: `files`, `notify`, …
    pub needs: Vec<String>,
    /// The origins it may reach over the network: `https://api.example.com`.
    pub network: Vec<String>,
    /// Its title and what it is about, in each language it has them in;
    /// `""` is the default, English.
    titles: BTreeMap<String, String>,
    abouts: BTreeMap<String, String>,
}

impl Manifest {
    /// Reads a manifest; lines it does not know are passed over.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let mut manifest = Self::default();
        for (key, value) in text.lines().filter_map(|line| line.split_once(':')) {
            let value = value.trim().to_owned();
            let (field, language) = key.trim().split_once('.').unwrap_or((key.trim(), ""));
            match field {
                "name" => manifest.name = value,
                "version" => manifest.version = value,
                "publisher" => manifest.publisher = value,
                "needs" => manifest.needs = value.split_whitespace().map(str::to_owned).collect(),
                "network" => {
                    manifest.network = value.split_whitespace().map(str::to_owned).collect();
                }
                "title" => _ = manifest.titles.insert(language.to_owned(), value),
                "about" => _ = manifest.abouts.insert(language.to_owned(), value),
                _ => {}
            }
        }
        manifest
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

    /// As its package's `bek-manifest` section holds it.
    #[must_use]
    pub fn packed(&self) -> bek_manifest::Manifest {
        let mut permissions: Vec<Permission> =
            self.needs.iter().cloned().map(Permission::Named).collect();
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
        let mut manifest = Self {
            name: packed.name,
            version: packed.version,
            publisher,
            network: packed.permissions.iter().flat_map(network_of).collect(),
            needs: packed.permissions.iter().filter_map(named).collect(),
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

fn named(permission: &Permission) -> Option<String> {
    match permission {
        Permission::Named(name) => Some(name.clone()),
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

    const CALCULATOR: &str = "name: calculator\nversion: 1\ntitle: Calculator\n\
        title.uz: Kalkulyator\nabout: Add numbers\npublisher: bek\nneeds: files notify\n";

    #[test]
    fn a_manifest_is_read_field_by_field() {
        let manifest = Manifest::parse(CALCULATOR);
        assert_eq!(manifest.name, "calculator");
        assert_eq!(manifest.version, "1");
        assert_eq!(manifest.publisher, "bek");
        assert!(manifest.needs("files") && manifest.needs("notify"));
        assert!(!manifest.needs("camera"));
    }

    #[test]
    fn a_manifest_packed_into_a_component_reads_back_signed() {
        let manifest = Manifest::parse(
            "name: calculator\nversion: 2\ntitle: Calculator\ntitle.uz: Kalkulyator\n\
             about: Add numbers\nabout.ru: Складывает числа\nneeds: files notify\n\
             network: https://api.example.com\n",
        );
        let component = b"\0asm\x0d\0\x01\0";
        let packed = bek_manifest::with_manifest(component, &manifest.packed()).unwrap();
        let key = bek_manifest::Key::from_bytes(&[7; 32]);
        let signed = bek_manifest::sign(&packed, &key).unwrap();
        let read = Manifest::of_component(&signed).unwrap();
        assert_eq!(read.publisher.len(), 26, "the publisher is the key's: {}", read.publisher);
        assert_eq!(Manifest { publisher: String::new(), ..read }, manifest);
        let mut changed = signed.clone();
        changed[9] ^= 1;
        assert!(Manifest::of_component(&changed).is_err(), "changed after it was signed");
        assert_eq!(Manifest::of_component(&packed).unwrap().publisher, "", "nobody signed it");
    }

    #[test]
    fn a_title_falls_back_to_english_then_to_the_name() {
        let manifest = Manifest::parse(CALCULATOR);
        assert_eq!(manifest.title("uz"), "Kalkulyator");
        assert_eq!(manifest.title("ru"), "Calculator");
        assert_eq!(manifest.about("uz"), "Add numbers");
        assert_eq!(Manifest::parse("name: clock").title("en"), "clock");
    }
}
