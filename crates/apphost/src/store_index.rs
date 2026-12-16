//! A repository's index as the phone's Store app is shown it: each app in
//! the phone's language, its page, and the front. What is installed, and
//! what is happening, the embedder adds.

use std::collections::HashMap;

use package::page::{self, Picture};
use package::{Entry, Index};

use crate::store::{Banner, Listed, Shelf, StorePage, StorePicture, StoreView};

impl StoreView {
    /// What `index` lists, in `language`, nothing of it installed.
    #[must_use]
    pub fn of_index(index: &Index, language: &str) -> Self {
        let pages: HashMap<String, StorePage> = index
            .apps
            .iter()
            .filter_map(|entry| Some((entry.manifest.name.clone(), page_of(entry, language)?)))
            .collect();
        let front = index.front.clone().unwrap_or_default();
        Self {
            listings: index.apps.iter().map(|entry| listed(entry, language)).collect(),
            pages,
            banners: front.banners.iter().map(|shown| banner(shown, language)).collect(),
            shelves: front.shelves.iter().map(|shown| shelf(shown, language)).collect(),
            ..Self::default()
        }
    }
}

fn listed(entry: &Entry, language: &str) -> Listed {
    let app = entry.app();
    Listed {
        title: app.title(language).to_owned(),
        about: app.about(language).to_owned(),
        name: app.name,
        version: app.version,
        installed: None,
        needs: app.needs,
        network: app.network,
        size: entry.size,
    }
}

fn page_of(entry: &Entry, language: &str) -> Option<StorePage> {
    let page = entry.page.clone()?;
    let texts = page::said_in(&page.texts, language).cloned().unwrap_or_default();
    let shots = page::said_in(&page.shots, language).into_iter().flatten().map(picture).collect();
    Some(StorePage {
        category: page.category,
        publisher: page.publisher,
        updated: page.updated,
        website: page.website,
        bek_phone: page.bek_phone,
        icon: page.icon.as_ref().map(picture),
        description: texts.description,
        news: texts.news,
        shots,
    })
}

fn banner(shown: &page::Banner, language: &str) -> Banner {
    let texts = page::said_in(&shown.texts, language).cloned().unwrap_or_default();
    Banner {
        app: shown.app.clone(),
        title: texts.title,
        text: texts.text,
        ground: picture(&shown.ground),
        art: shown.art.as_ref().map(picture),
    }
}

fn shelf(shown: &page::Shelf, language: &str) -> Shelf {
    let title = page::said_in(&shown.titles, language).cloned().unwrap_or_default();
    Shelf { title, apps: shown.apps.clone() }
}

fn picture(shown: &Picture) -> StorePicture {
    StorePicture { file: shown.file.clone(), width: shown.width, height: shown.height }
}
