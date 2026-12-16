//! The phone's store the preview stands in for (`--store`): a repository's
//! folder on this computer, as `bek-app index` made it. What a Store app
//! asks of it happens in the preview's own copy: an app is installed, or
//! removed, at once and nowhere but there.

use std::fs;
use std::path::{Path, PathBuf};

use apphost::{DeviceKind, StoreAsk, StoreShown, StoreView};
use package::Index;
use render::Bitmap;

/// The store, as its folder and what was asked of it left it.
pub struct Store {
    folder: PathBuf,
    pub view: StoreView,
}

impl Store {
    /// The repository in `folder`, its apps in `language`; those of
    /// `installed` (`name` or `name=version`) installed.
    ///
    /// # Errors
    ///
    /// When it has no index that can be read.
    pub fn open(folder: &Path, language: &str, installed: &[String]) -> Result<Self, String> {
        let path = folder.join("index.json");
        let json = fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        let index: Index = serde_json::from_slice(&json)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let view =
            StoreView { device: DeviceKind::Desktop, ..StoreView::of_index(&index, language) };
        let mut store = Self { folder: folder.to_owned(), view };
        for app in installed {
            let (name, version) = app.split_once('=').unwrap_or((app, ""));
            store.install(name, Some(version).filter(|version| !version.is_empty()));
        }
        Ok(store)
    }

    /// `ask` done: the picture it asked for, when it did.
    pub fn answer(&mut self, ask: &StoreAsk) -> Option<(StoreShown, Option<Bitmap>)> {
        match ask {
            StoreAsk::Picture(asked) => {
                let within = !asked.file.contains("..") && !asked.file.starts_with('/');
                let bytes = within.then(|| fs::read(self.folder.join(&asked.file)).ok()).flatten();
                return Some((asked.clone(), bytes.and_then(|bytes| asked.read(&bytes))));
            }
            StoreAsk::Install(name) => self.install(name, None),
            StoreAsk::Uninstall(name) => {
                if let Some(app) = self.view.listings.iter_mut().find(|app| app.name == *name) {
                    app.installed = None;
                }
                self.view.allowed.remove(name);
            }
            StoreAsk::Allow { name, need, on } => {
                let allowed = self.view.allowed.entry(name.clone()).or_default();
                allowed.retain(|kept| kept != need);
                allowed.extend(on.then(|| need.clone()));
            }
            StoreAsk::Refresh
            | StoreAsk::Open(_)
            | StoreAsk::AddToHome(_)
            | StoreAsk::Browse(_) => {}
        }
        None
    }

    /// `name` installed at `version`, else at the one listed.
    fn install(&mut self, name: &str, version: Option<&str>) {
        let Some(app) = self.view.listings.iter_mut().find(|app| app.name == name) else {
            return;
        };
        app.installed = Some(version.unwrap_or(&app.version).to_owned());
        let mut allowed = app.needs.clone();
        if !app.network.is_empty() && !allowed.iter().any(|need| need == "network") {
            allowed.push("network".to_owned());
        }
        self.view.allowed.insert(name.to_owned(), allowed);
    }
}
