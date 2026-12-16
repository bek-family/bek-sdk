//! What a repository tells of its apps beside their packages, for a store
//! to show: an app's page (its category, its icon, its screenshots, what
//! it is in full, what is new in it) and the store's front (its banners,
//! its shelves of apps). It travels in the index, signed with it; its
//! pictures are files of the repository's, each held to the size and the
//! SHA-256 the index lists. A store that does not know of it reads the
//! index as before.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::index::sha256;

/// What is said in each language, by its code (`uz`).
pub type Said<T> = BTreeMap<String, T>;

/// `said` in `language`, else in English, else in any.
#[must_use]
pub fn said_in<'a, T>(said: &'a Said<T>, language: &str) -> Option<&'a T> {
    said.get(language).or_else(|| said.get("en")).or_else(|| said.values().next())
}

/// An app's page in a store.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Page {
    /// What kind of app it is: `tools`, `media`.
    pub category: String,
    /// Who made it, by name.
    pub publisher: String,
    /// The day its version came out: `2026-12-15`.
    pub updated: String,
    /// Its site; empty for none.
    pub website: String,
    /// Whether what it does, only a Bek phone can: it calls, it sends
    /// messages.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub bek_phone: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<Picture>,
    pub texts: Said<Texts>,
    /// Its screenshots, in the order they are shown.
    pub shots: Said<Vec<Picture>>,
}

/// What an app's page says in a language.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Texts {
    /// What it is, in full: paragraphs, an empty line between two.
    pub description: String,
    /// What is new in its version.
    pub news: String,
}

/// A store's front page.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Front {
    pub banners: Vec<Banner>,
    pub shelves: Vec<Shelf>,
}

/// A banner for an app: its words over a picture of its own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Banner {
    pub app: String,
    pub texts: Said<BannerTexts>,
    /// What is under its words, from edge to edge.
    pub ground: Picture,
    /// What stands at its end, on the ground.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub art: Option<Picture>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BannerTexts {
    pub title: String,
    pub text: String,
}

/// A row of apps under a title.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shelf {
    pub titles: Said<String>,
    pub apps: Vec<String>,
}

/// A picture of the repository's, PNG or JPEG.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Picture {
    /// Its file, from the index's folder: `pages/notes/icon.png`.
    pub file: String,
    pub width: u32,
    pub height: u32,
    pub size: u64,
    /// In hexadecimal.
    pub sha256: String,
}

impl Picture {
    /// The entry for `bytes`, served as `file`.
    ///
    /// # Errors
    ///
    /// When it is neither PNG nor JPEG.
    pub fn of(bytes: &[u8], file: &str) -> Result<Self, String> {
        let (width, height) = dimensions(bytes).ok_or(format!("{file} is no PNG or JPEG"))?;
        let (size, sha256) = (bytes.len() as u64, sha256(bytes));
        Ok(Self { file: file.to_owned(), width, height, size, sha256 })
    }

    /// Whether `bytes` are the picture the index lists.
    #[must_use]
    pub fn is(&self, bytes: &[u8]) -> bool {
        bytes.len() as u64 == self.size && sha256(bytes) == self.sha256
    }
}

/// A PNG's or a JPEG's width and height, read from its header.
fn dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
    const JPEG: &[u8] = &[0xFF, 0xD8];
    if bytes.starts_with(PNG) {
        let side = |at: usize| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
        return Some((side(16)?, side(20)?));
    }
    if bytes.starts_with(JPEG) { jpeg_dimensions(bytes) } else { None }
}

/// A JPEG's, from its frame's segment (`SOF`), the others passed over.
fn jpeg_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let pair = |at: usize| Some(u16::from_be_bytes(bytes.get(at..at + 2)?.try_into().ok()?));
    let mut at = 2;
    loop {
        let marker = *bytes.get(at + 1)?;
        // 0xC4, 0xC8 and 0xCC are tables and the like, not frames.
        let frame = matches!(marker, 0xC0..=0xCF) && !matches!(marker, 0xC4 | 0xC8 | 0xCC);
        if frame {
            return Some((u32::from(pair(at + 7)?), u32::from(pair(at + 5)?)));
        }
        at += 2 + usize::from(pair(at + 2)?);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_says_its_size_and_is_itself_only() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend([0, 0, 2, 0, 0, 0, 1, 0]);
        let picture = Picture::of(&png, "icon.png").unwrap();
        assert_eq!((picture.width, picture.height), (512, 256));
        assert!(picture.is(&png) && !picture.is(&png[1..]));
        assert!(Picture::of(b"GIF89a", "icon.gif").is_err());
    }

    #[test]
    fn a_jpegs_size_is_its_frames() {
        let jpeg = [
            0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 1, 2, 0xFF, 0xC4, 0, 3, 9, 0xFF, 0xC0, 0, 8, 8, 1, 0, 2,
            0, 1,
        ];
        assert_eq!(dimensions(&jpeg), Some((512, 256)));
        assert_eq!(dimensions(&jpeg[..12]), None, "cut short");
    }

    #[test]
    fn what_is_said_is_in_the_language_else_in_english() {
        let said: Said<&str> = [("en", "Notes"), ("uz", "Eslatmalar")]
            .map(|(language, words)| (language.to_owned(), words))
            .into();
        assert_eq!(said_in(&said, "uz"), Some(&"Eslatmalar"));
        assert_eq!(said_in(&said, "kk"), Some(&"Notes"));
        assert_eq!(said_in::<&str>(&Said::new(), "uz"), None);
    }
}
