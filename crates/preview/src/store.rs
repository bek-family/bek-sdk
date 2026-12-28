//! The phone's store the preview stands in for (`--store`): a repository's
//! folder on this computer, as `bek-app index` made it. What a Store app
//! asks of it happens in the preview's own copy: an app is installed, or
//! removed, at once and nowhere but there; one that was on its way as the
//! preview began (`notes@62`) stays there until it is stopped.

use std::fs;
use std::path::{Path, PathBuf};

use apphost::{DeviceKind, Stage, StoreAsk, StoreJob, StoreShown, StoreView};
use package::Index;
use render::Bitmap;

/// The day each is said to be installed: the one before the preview's.
const INSTALLED_ON: &str = "2026-11-09";

/// The store, as its folder and what was asked of it left it.
pub struct Store {
    folder: PathBuf,
    pub view: StoreView,
}

impl Store {
    /// The repository in `folder`, its apps in `language`; those of
    /// `installed` (`name` or `name=version`) installed, or on their way
    /// (`name@62`, held `name@62-`, failed `name@!`; an update of what is
    /// here, `name=version@62`).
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
            store.found(app);
        }
        Ok(store)
    }

    /// `app` here or on its way, as the preview was told of it.
    fn found(&mut self, app: &str) {
        let (app, went) = app.split_once('@').map_or((app, None), |(app, went)| (app, Some(went)));
        let (name, version) = app.split_once('=').unwrap_or((app, ""));
        if went.is_none() || !version.is_empty() {
            self.install(name, Some(version).filter(|version| !version.is_empty()));
        }
        if let Some(went) = went {
            self.on_way(name, went);
        }
    }

    /// The icon of the app called `name`, as the repository has it.
    #[must_use]
    pub fn icon(&self, name: &str) -> Option<Vec<u8>> {
        fs::read(self.folder.join(&self.view.pages.get(name)?.icon.as_ref()?.file)).ok()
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
            StoreAsk::UpdateAll => {
                let newer = |app: &apphost::Listed| {
                    let installed = app.installed.as_ref()?;
                    package::newer(&app.version, installed).then(|| app.name.clone())
                };
                let newer: Vec<String> = self.view.listings.iter().filter_map(newer).collect();
                for name in newer {
                    self.install(&name, None);
                }
            }
            StoreAsk::Stop(name) => self.view.jobs.retain(|job| job.name != *name),
            StoreAsk::Pause { name, on } => {
                self.view.paused.retain(|paused| paused != name);
                self.view.paused.extend(on.then(|| name.clone()));
            }
            StoreAsk::Refresh
            | StoreAsk::Open(_)
            | StoreAsk::AddToHome(_)
            | StoreAsk::Browse(_) => {}
        }
        None
    }

    /// `name` on its way: so many percent of it here, held there, or failed;
    /// without a name, it is the repository that did not come (`@!`).
    fn on_way(&mut self, name: &str, went: &str) {
        let why = || "example.com did not answer".to_owned();
        if name.is_empty() {
            self.view = StoreView {
                failure: Some(why()),
                device: self.view.device,
                ..StoreView::default()
            };
            return;
        }
        let name = name.to_owned();
        let percent = went.trim_end_matches('-').parse().ok();
        let stage = match percent {
            Some(100..) => Stage::Installing,
            Some(percent) => Stage::Fetching(percent),
            None => Stage::Failed(why()),
        };
        self.view.paused.extend(went.ends_with('-').then(|| name.clone()));
        self.view.jobs.push(StoreJob { name, stage });
    }

    /// `name` installed at `version`, else at the one listed.
    fn install(&mut self, name: &str, version: Option<&str>) {
        let Some(app) = self.view.listings.iter_mut().find(|app| app.name == name) else {
            return;
        };
        app.installed = Some(version.unwrap_or(&app.version).to_owned());
        self.view.installed_on.insert(name.to_owned(), INSTALLED_ON.to_owned());
        self.view.jobs.retain(|job| job.name != name);
        let mut allowed = app.needs.clone();
        if !app.network.is_empty() && !allowed.iter().any(|need| need == "network") {
            allowed.push("network".to_owned());
        }
        self.view.allowed.insert(name.to_owned(), allowed);
    }
}

#[cfg(test)]
mod tests {
    use apphost::Listed;

    use super::*;

    fn store(names: &[&str]) -> Store {
        let listed = |name: &&str| Listed {
            name: (*name).to_owned(),
            version: "2".to_owned(),
            ..Listed::default()
        };
        let listings = names.iter().map(listed).collect();
        Store { folder: PathBuf::new(), view: StoreView { listings, ..StoreView::default() } }
    }

    #[test]
    fn an_app_is_said_to_be_here_on_its_way_or_not_to_have_come() {
        let mut store = store(&["notes", "music", "files", "clock"]);
        for app in ["notes=1@62-", "music@100", "files@!", "clock"] {
            store.found(app);
        }
        let jobs: Vec<_> = store.view.jobs.iter().map(|job| (&*job.name, &job.stage)).collect();
        assert!(matches!(
            jobs[..],
            [
                ("notes", Stage::Fetching(62)),
                ("music", Stage::Installing),
                ("files", Stage::Failed(_)),
            ]
        ));
        assert_eq!(store.view.paused.iter().collect::<Vec<_>>(), ["notes"]);
        let installed: Vec<_> =
            store.view.listings.iter().map(|app| app.installed.as_deref()).collect();
        assert_eq!(installed, [Some("1"), None, None, Some("2")]);
        store.found("@!");
        assert!(store.view.listings.is_empty() && store.view.failure.is_some());
    }

    #[test]
    fn all_that_is_newer_is_updated_at_once() {
        let mut store = store(&["notes", "music", "files"]);
        for app in ["notes=1", "music=1@50-"] {
            store.found(app);
        }
        _ = store.answer(&StoreAsk::UpdateAll);
        let installed: Vec<_> =
            store.view.listings.iter().map(|app| app.installed.as_deref()).collect();
        assert_eq!(installed, [Some("2"), Some("2"), None], "a new one is not installed");
        assert!(store.view.jobs.is_empty());
    }
}
