//! What a repository tells a store of its apps, read from its folder for
//! the index: an app's page from `pages/<app>/` — `page.toml`, `icon.png`
//! and its screenshots, `shots/<language>-<number>.jpg` (or `.png`) — and
//! the store's front from `front/front.toml`, its pictures beside it.
//!
//! ```toml
//! category = "tools"
//! publisher = "bek-family"
//! updated = "2026-12-15"
//! bek_phone = true   # what it does, only a Bek phone can (false)
//!
//! [description]
//! en = "…"
//!
//! [news]
//! en = "…"
//! ```
//!
//! ```toml
//! [[banner]]
//! app = "weather"
//! ground = "weather-ground.jpg"
//! art = "weather-art.png"
//! title = { en = "…" }
//! text = { en = "…" }
//!
//! [[shelf]]
//! title = { en = "…" }
//! apps = ["notes", "todo"]
//! ```

use std::fs;
use std::path::Path;

use package::page::{Banner, BannerTexts, Front, Page, Picture, Said, Shelf, Texts};
use serde::Deserialize;
use serde::de::DeserializeOwned;

/// The languages a page's screenshots and words are in.
const LANGUAGES: [&str; 3] = ["en", "uz", "ru"];
/// The largest picture a repository lists: a store reads no larger.
const LARGEST: usize = 2 << 20;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenPage {
    category: String,
    publisher: String,
    updated: String,
    #[serde(default)]
    website: String,
    #[serde(default)]
    bek_phone: bool,
    description: Said<String>,
    #[serde(default)]
    news: Said<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenFront {
    #[serde(default)]
    banner: Vec<WrittenBanner>,
    #[serde(default)]
    shelf: Vec<WrittenShelf>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenBanner {
    app: String,
    ground: String,
    art: Option<String>,
    title: Said<String>,
    text: Said<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenShelf {
    title: Said<String>,
    apps: Vec<String>,
}

/// The page of `app` in the repository in `folder`; none when it has none.
///
/// # Errors
///
/// When its page is not as a page is written, or a picture is not one.
pub fn page(folder: &Path, app: &str) -> Result<Option<Page>, String> {
    let own = format!("pages/{app}");
    let Some(written) = read::<WrittenPage>(&folder.join(&own).join("page.toml"))? else {
        return Ok(None);
    };
    let mut texts: Said<Texts> = Said::new();
    for (language, description) in written.description {
        description.trim().clone_into(&mut texts.entry(language).or_default().description);
    }
    for (language, news) in written.news {
        news.trim().clone_into(&mut texts.entry(language).or_default().news);
    }
    let icon = picture(folder, &format!("{own}/icon.png"))?;
    let mut shots = Said::new();
    for language in LANGUAGES {
        let taken = shots_in(folder, &format!("{own}/shots"), language)?;
        if !taken.is_empty() {
            shots.insert(language.to_owned(), taken);
        }
    }
    let WrittenPage { category, publisher, updated, website, bek_phone, .. } = written;
    let icon = Some(icon);
    Ok(Some(Page { category, publisher, updated, website, bek_phone, icon, texts, shots }))
}

/// The store's front of the repository in `folder`, every app it names
/// one of `apps`; none when it has none.
///
/// # Errors
///
/// When it is not as a front is written, names an app the repository has
/// not, or a picture is not one.
pub fn front(folder: &Path, apps: &[String]) -> Result<Option<Front>, String> {
    let Some(written) = read::<WrittenFront>(&folder.join("front/front.toml"))? else {
        return Ok(None);
    };
    let named = written.banner.iter().map(|banner| &banner.app);
    let in_rows = written.shelf.iter().flat_map(|shelf| &shelf.apps);
    if let Some(unknown) = named.chain(in_rows).find(|name| !apps.contains(name)) {
        return Err(format!("front/front.toml: the repository has no {unknown}"));
    }
    let banners: Result<_, String> =
        written.banner.into_iter().map(|banner| banner_of(folder, banner)).collect();
    let rows = written.shelf.into_iter();
    let shelves = rows.map(|shelf| Shelf { titles: shelf.title, apps: shelf.apps }).collect();
    Ok(Some(Front { banners: banners?, shelves }))
}

fn banner_of(folder: &Path, written: WrittenBanner) -> Result<Banner, String> {
    let mut texts: Said<BannerTexts> = Said::new();
    for (language, title) in written.title {
        texts.entry(language).or_default().title = title;
    }
    for (language, text) in written.text {
        texts.entry(language).or_default().text = text;
    }
    let beside = |file: String| picture(folder, &format!("front/{file}"));
    let (ground, art) = (beside(written.ground)?, written.art.map(beside).transpose()?);
    Ok(Banner { app: written.app, texts, ground, art })
}

/// The screenshots in `language` in the folder `under`, by their numbers.
fn shots_in(folder: &Path, under: &str, language: &str) -> Result<Vec<Picture>, String> {
    let begins = format!("{language}-");
    let entries = fs::read_dir(folder.join(under)).into_iter().flatten().flatten();
    let mut names: Vec<String> = entries
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.starts_with(&begins))
        .collect();
    names.sort();
    names.iter().map(|name| picture(folder, &format!("{under}/{name}"))).collect()
}

/// The picture in `file` of the repository in `folder`.
fn picture(folder: &Path, file: &str) -> Result<Picture, String> {
    let bytes = fs::read(folder.join(file)).map_err(|error| format!("{file}: {error}"))?;
    if bytes.len() > LARGEST {
        return Err(format!("{file}: a picture is at most {} MiB", LARGEST >> 20));
    }
    Picture::of(&bytes, file)
}

/// What the file at `path` says; none when there is no such file.
fn read<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, String> {
    match fs::read_to_string(path) {
        Ok(text) => toml::from_str(&text)
            .map(Some)
            .map_err(|error| format!("{}: {}", path.display(), error.message())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A PNG's header, 4 by 4.
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x04\0\0\0\x04";

    /// A repository's folder with a page for `notes` and a front.
    fn repository(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("bek-pages-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let write = |file: &str, bytes: &[u8]| {
            let path = folder.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        };
        let page = "category = 'tools'\npublisher = 'bek'\nupdated = '2026-12-15'\n\
                    [description]\nen = 'Notes.'\nuz = 'Eslatmalar.'\n[news]\nen = 'First.'\n";
        write("pages/notes/page.toml", page.as_bytes());
        let pictures = ["icon.png", "shots/en-2.png", "shots/en-1.png", "shots/uz-1.png"];
        for file in pictures {
            write(&format!("pages/notes/{file}"), PNG);
        }
        let front = "[[banner]]\napp = 'notes'\nground = 'a.png'\ntitle = { en = 'Write' }\n\
                     text = { en = 'It down' }\n[[shelf]]\ntitle = { en = 'All' }\napps = ['notes']";
        write("front/front.toml", front.as_bytes());
        write("front/a.png", PNG);
        folder
    }

    #[test]
    fn an_apps_page_has_its_words_its_icon_and_its_shots_in_order() {
        let folder = repository("page");
        let page = page(&folder, "notes").unwrap().unwrap();
        assert_eq!(page.texts["uz"].description, "Eslatmalar.");
        assert_eq!(page.texts["en"].news, "First.");
        assert_eq!(page.icon.unwrap().file, "pages/notes/icon.png");
        let files: Vec<&str> = page.shots["en"].iter().map(|shot| shot.file.as_str()).collect();
        assert_eq!(files, ["pages/notes/shots/en-1.png", "pages/notes/shots/en-2.png"]);
        assert_eq!(super::page(&folder, "music").unwrap(), None);
    }

    #[test]
    fn a_front_names_only_the_repositorys_apps() {
        let folder = repository("front");
        let front = front(&folder, &["notes".to_owned()]).unwrap().unwrap();
        assert_eq!(front.banners[0].texts["en"].title, "Write");
        assert_eq!(front.shelves[0].apps, ["notes"]);
        assert!(super::front(&folder, &[]).unwrap_err().contains("no notes"));
    }
}
