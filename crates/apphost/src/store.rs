//! The phone's store as its Store app sees it (`store`): what the phone
//! gave the app of its repository, and what the app asked, for the phone
//! to take after the app's update. Only for an app whose manifest needs
//! store: another sees nothing listed, and asks in vain.

use std::collections::HashMap;

use image::imageops::FilterType;

use crate::bindings::bek::phone::store::{self, Host, Listing};
pub use crate::bindings::bek::phone::store::{
    Banner, DeviceKind, Job as StoreJob, Page as StorePage, Picture as StorePicture, Shelf, Stage,
};
use crate::host_api::bitmap;
use crate::state::AppState;

/// The most asks an app may leave untaken, and the longest name in one.
const MAX_ASKS: usize = 64;
const MAX_NAME: usize = 64;
/// The longest file or address in one.
const MAX_ADDRESS: usize = 512;
/// The widest a picture is asked for, in the page's pixels.
const MAX_WIDTH: u32 = 2048;

/// An app the repository lists, as the Store app is shown it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    /// In the phone's language.
    pub title: String,
    pub about: String,
    /// The version the repository has, and the one installed, if it is.
    pub version: String,
    pub installed: Option<String>,
    pub needs: Vec<String>,
    pub network: Vec<String>,
    pub size: u64,
}

/// What the phone's store is doing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Activity {
    #[default]
    Idle,
    Reading,
    /// Installing the app named, or updating it.
    Installing(String),
}

/// The store as the phone shows it to its Store app.
#[derive(Clone, Debug)]
pub struct StoreView {
    pub listings: Vec<Listed>,
    pub activity: Activity,
    /// Why what was last asked went wrong, if it did.
    pub failure: Option<String>,
    /// The repository's pages, by their apps' names, and its front.
    pub pages: HashMap<String, StorePage>,
    pub banners: Vec<Banner>,
    pub shelves: Vec<Shelf>,
    pub jobs: Vec<StoreJob>,
    pub device: DeviceKind,
    /// What each app installed is let do, by its name.
    pub allowed: HashMap<String, Vec<String>>,
    /// Those whose fetching is held; and the day each installed was, by its
    /// name.
    pub paused: Vec<String>,
    pub installed_on: HashMap<String, String>,
}

impl Default for StoreView {
    fn default() -> Self {
        Self {
            listings: Vec::new(),
            activity: Activity::Idle,
            failure: None,
            pages: HashMap::new(),
            banners: Vec::new(),
            shelves: Vec::new(),
            jobs: Vec::new(),
            device: DeviceKind::BekPhone,
            allowed: HashMap::new(),
            paused: Vec::new(),
            installed_on: HashMap::new(),
        }
    }
}

/// What the Store app asked of the phone's store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreAsk {
    Refresh,
    Install(String),
    Uninstall(String),
    /// A picture of the repository's, for [`crate::App::give_store_picture`].
    Picture(StoreShown),
    Open(String),
    AddToHome(String),
    Allow {
        name: String,
        need: String,
        on: bool,
    },
    /// An https address, for the device's browser.
    Browse(String),
    /// The work under way on an app ended; its package's fetching held, or
    /// gone on with.
    Stop(String),
    Pause {
        name: String,
        on: bool,
    },
    /// Each app that has a newer version updated, but for those that would
    /// be let do more.
    UpdateAll,
}

/// A picture of the repository's the Store app shows, at a width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shown {
    Asked,
    /// It did not come: not asked for again until
    /// [`StorePictures::forget_missing`].
    Missing,
    At(u32),
}

/// The repository's pictures the Store app shows, by their file and the
/// width of the page's pixels each is shown at.
pub struct StorePictures {
    shown: HashMap<(String, u32), Shown>,
    /// How many of the screen's pixels a pixel of the page is.
    density: f32,
}

impl Default for StorePictures {
    fn default() -> Self {
        Self { shown: HashMap::new(), density: 1.0 }
    }
}

impl StorePictures {
    /// `picture`'s number, `handle`, or none when it did not come.
    pub fn came(&mut self, picture: &StoreShown, handle: Option<u32>) {
        let StoreShown { file, width, pixels } = picture;
        // One asked for before the density changed is not shown.
        if *pixels == self.pixels(*width) {
            let shown = handle.map_or(Shown::Missing, Shown::At);
            self.shown.insert((file.clone(), *width), shown);
        }
    }

    /// The page's pixels are `density` of the screen's from now on:
    /// whether that is new, and each picture to be asked for again.
    pub fn set_density(&mut self, density: f32) -> bool {
        let new = (self.density - density).abs() > f32::EPSILON;
        if new {
            self.density = density;
            self.shown.clear();
        }
        new
    }

    /// Those that did not come asked for again when next shown.
    pub fn forget_missing(&mut self) {
        self.shown.retain(|_, shown| *shown != Shown::Missing);
    }

    fn pixels(&self, width: u32) -> u32 {
        (width as f32 * self.density).round() as u32
    }
}

/// A picture the Store app asked for: the repository's file, the width it
/// is shown at in the page's pixels, and how many of the screen's that is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreShown {
    pub file: String,
    pub width: u32,
    pub pixels: u32,
}

impl StoreShown {
    /// The picture in `bytes`, PNG or JPEG, as it looks best as wide as it
    /// is shown: made smaller with care, never larger. It takes a while:
    /// done on a thread of the embedder's, and given to
    /// [`crate::App::give_store_picture`].
    #[must_use]
    pub fn read(&self, bytes: &[u8]) -> Option<render::Bitmap> {
        let picture = image::load_from_memory(bytes).ok()?.into_rgba8();
        if self.pixels >= picture.width() {
            return bitmap(picture).ok();
        }
        let height = picture.height() as f32 * self.pixels as f32 / picture.width() as f32;
        let (width, height) = (self.pixels.max(1), (height.round() as u32).max(1));
        bitmap(image::imageops::resize(&picture, width, height, FilterType::CatmullRom)).ok()
    }
}

impl AppState {
    fn ask_store(&mut self, ask: StoreAsk) {
        if self.may("store") && self.requests.store.len() < MAX_ASKS {
            self.requests.store.push(ask);
        }
    }
}

impl Host for AppState {
    fn listings(&mut self) -> wasmtime::Result<Vec<Listing>> {
        if !self.may("store") {
            return Ok(Vec::new());
        }
        Ok(self.store.listings.iter().cloned().map(listing).collect())
    }

    fn doing(&mut self) -> wasmtime::Result<store::Activity> {
        Ok(match &self.store.activity {
            Activity::Idle => store::Activity::Idle,
            Activity::Reading => store::Activity::Reading,
            Activity::Installing(name) => store::Activity::Installing(name.clone()),
        })
    }

    fn failure(&mut self) -> wasmtime::Result<Option<String>> {
        Ok(self.store.failure.clone())
    }

    fn refresh(&mut self) -> wasmtime::Result<()> {
        self.ask_store(StoreAsk::Refresh);
        Ok(())
    }

    fn install(&mut self, name: String) -> wasmtime::Result<()> {
        if name.len() <= MAX_NAME {
            self.ask_store(StoreAsk::Install(name));
        }
        Ok(())
    }

    fn uninstall(&mut self, name: String) -> wasmtime::Result<()> {
        if name.len() <= MAX_NAME {
            self.ask_store(StoreAsk::Uninstall(name));
        }
        Ok(())
    }

    fn page_of(&mut self, name: String) -> wasmtime::Result<Option<StorePage>> {
        Ok(self.store.pages.get(&name).filter(|_| self.may("store")).cloned())
    }

    fn banners(&mut self) -> wasmtime::Result<Vec<Banner>> {
        Ok(if self.may("store") { self.store.banners.clone() } else { Vec::new() })
    }

    fn shelves(&mut self) -> wasmtime::Result<Vec<Shelf>> {
        Ok(if self.may("store") { self.store.shelves.clone() } else { Vec::new() })
    }

    fn show(&mut self, file: String, width: u32) -> wasmtime::Result<Option<u32>> {
        if !self.may("store") || file.len() > MAX_ADDRESS {
            return Ok(None);
        }
        let width = width.min(MAX_WIDTH);
        let key = (file.clone(), width);
        match self.store_pictures.shown.get(&key) {
            Some(Shown::At(handle)) => return Ok(Some(*handle)),
            None if self.requests.store.len() < MAX_ASKS => {
                let pixels = self.store_pictures.pixels(width);
                self.store_pictures.shown.insert(key, Shown::Asked);
                self.requests.store.push(StoreAsk::Picture(StoreShown { file, width, pixels }));
            }
            _ => {}
        }
        Ok(None)
    }

    fn jobs(&mut self) -> wasmtime::Result<Vec<StoreJob>> {
        Ok(self.store.jobs.clone())
    }

    fn device(&mut self) -> wasmtime::Result<DeviceKind> {
        Ok(self.store.device)
    }

    fn open(&mut self, name: String) -> wasmtime::Result<()> {
        if name.len() <= MAX_NAME {
            self.ask_store(StoreAsk::Open(name));
        }
        Ok(())
    }

    fn add_to_home(&mut self, name: String) -> wasmtime::Result<()> {
        if name.len() <= MAX_NAME {
            self.ask_store(StoreAsk::AddToHome(name));
        }
        Ok(())
    }

    fn allowed(&mut self, name: String) -> wasmtime::Result<Vec<String>> {
        Ok(self.store.allowed.get(&name).cloned().unwrap_or_default())
    }

    fn allow(&mut self, name: String, need: String, on: bool) -> wasmtime::Result<()> {
        if name.len() <= MAX_NAME && need.len() <= MAX_NAME {
            self.ask_store(StoreAsk::Allow { name, need, on });
        }
        Ok(())
    }

    fn stop(&mut self, name: String) -> wasmtime::Result<()> {
        if name.len() <= MAX_NAME {
            self.ask_store(StoreAsk::Stop(name));
        }
        Ok(())
    }

    fn pause(&mut self, name: String, on: bool) -> wasmtime::Result<()> {
        if name.len() <= MAX_NAME {
            self.ask_store(StoreAsk::Pause { name, on });
        }
        Ok(())
    }

    fn update_all(&mut self) -> wasmtime::Result<()> {
        self.ask_store(StoreAsk::UpdateAll);
        Ok(())
    }

    fn paused(&mut self, name: String) -> wasmtime::Result<bool> {
        Ok(self.store.paused.contains(&name))
    }

    fn installed_on(&mut self, name: String) -> wasmtime::Result<Option<String>> {
        Ok(self.store.installed_on.get(&name).cloned())
    }

    fn browse(&mut self, address: String) -> wasmtime::Result<()> {
        if address.starts_with("https://") && address.len() <= MAX_ADDRESS {
            self.ask_store(StoreAsk::Browse(address));
        }
        Ok(())
    }
}

fn listing(listed: Listed) -> Listing {
    let Listed { name, title, about, version, installed, needs, network, size } = listed;
    Listing { name, title, about, version, installed, needs, network, size }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calls::tests::state;

    /// A PNG 8 by 4, all one color.
    fn png() -> Vec<u8> {
        let mut bytes = std::io::Cursor::new(Vec::new());
        let picture = image::RgbaImage::from_pixel(8, 4, image::Rgba([10, 20, 30, 255]));
        picture.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        bytes.into_inner()
    }

    #[test]
    fn a_picture_is_asked_for_once_and_shown_at_the_width_it_is_wanted() {
        let mut state = state(&["store"]);
        state.store_pictures.set_density(2.0);
        assert_eq!(state.show("a.png".into(), 2).unwrap(), None);
        assert_eq!(state.show("a.png".into(), 2).unwrap(), None);
        let asked = StoreShown { file: "a.png".into(), width: 2, pixels: 4 };
        assert_eq!(state.requests.store, [StoreAsk::Picture(asked.clone())]);
        let picture = asked.read(&png()).unwrap();
        assert_eq!((picture.width(), picture.height()), (4, 2), "sharp on the screen");
        let handle = state.images.insert(picture);
        state.store_pictures.came(&asked, Some(handle));
        assert_eq!(state.show("a.png".into(), 2).unwrap(), Some(handle));
        let large = StoreShown { pixels: 100, ..asked.clone() }.read(&png()).unwrap();
        assert_eq!(large.width(), 8, "never larger than it is");
        assert!(asked.read(b"no picture").is_none());
    }

    #[test]
    fn a_picture_that_did_not_come_is_asked_for_again_only_when_told() {
        let mut state = state(&["store"]);
        state.show("a.png".into(), 2).unwrap();
        let StoreAsk::Picture(asked) = state.requests.store.remove(0) else {
            panic!("a picture is asked for");
        };
        state.store_pictures.came(&asked, None);
        state.show("a.png".into(), 2).unwrap();
        assert_eq!(state.requests.store, []);
        state.store_pictures.forget_missing();
        state.show("a.png".into(), 2).unwrap();
        assert_eq!(state.requests.store, [StoreAsk::Picture(asked)]);
    }

    #[test]
    fn the_store_app_updates_all_and_says_whether_they_update_by_themselves() {
        use crate::bindings::bek::phone::system::{Host as _, Setting};
        for (need, updates) in [("store", true), ("storage", false)] {
            let mut app = state(&[need]);
            app.update_all().unwrap();
            assert_eq!(app.requests.store.contains(&StoreAsk::UpdateAll), updates);
            let set = app.set(Setting::UpdateApps, "false".into()).unwrap();
            assert_eq!((set.is_ok(), app.requests.system_changed), (updates, updates));
            assert!(app.set(Setting::Dark, "true".into()).unwrap().is_err(), "no other one");
        }
    }

    #[test]
    fn only_the_store_app_asks_and_only_https_is_browsed() {
        let mut other = state(&["storage"]);
        other.open("notes".into()).unwrap();
        assert_eq!(other.show("a.png".into(), 2).unwrap(), None);
        assert_eq!(other.requests.store, []);
        let mut store = state(&["store"]);
        store.browse("http://example.com".into()).unwrap();
        store.browse("https://example.com".into()).unwrap();
        assert_eq!(store.requests.store, [StoreAsk::Browse("https://example.com".into())]);
    }
}
