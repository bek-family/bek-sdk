//! What an app says about itself, in the `manifest` beside its component:
//! a `key: value` line each, as the phone's apps have it.
//!
//! ```text
//! name: calculator
//! version: 1
//! title: Calculator
//! title.uz: Kalkulyator
//! about: Add, subtract, multiply and divide
//! publisher: bek
//! needs: files
//! network: https://api.example.com
//! ```

use std::collections::BTreeMap;

/// An app's manifest, read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Manifest {
    /// Its name, which its files are named by: `calculator`.
    pub name: String,
    pub version: String,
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
    fn a_title_falls_back_to_english_then_to_the_name() {
        let manifest = Manifest::parse(CALCULATOR);
        assert_eq!(manifest.title("uz"), "Kalkulyator");
        assert_eq!(manifest.title("ru"), "Calculator");
        assert_eq!(manifest.about("uz"), "Add numbers");
        assert_eq!(Manifest::parse("name: clock").title("en"), "clock");
    }
}
