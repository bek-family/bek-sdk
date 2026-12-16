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
        }
    }
}

/// What the Store app asked of the phone's store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreAsk {
    Refresh,
    Install(String),
    Uninstall(String),
    /// The picture of this file of the repository's, for
    /// [`crate::App::give_store_picture`].
    Picture(String),
    Open(String),
    AddToHome(String),
    Allow {
        name: String,
        need: String,
        on: bool,
    },
    /// An https address, for the device's browser.
    Browse(String),
}

/// The repository's pictures the Store app shows: each as it came, by its
/// file, and its number at each width it is shown at.
pub struct StorePictures {
    came: HashMap<String, Option<image::RgbaImage>>,
    shown: HashMap<(String, u32), u32>,
    /// How many of the screen's pixels a pixel of the page is.
    density: f32,
}

impl Default for StorePictures {
    fn default() -> Self {
        Self { came: HashMap::new(), shown: HashMap::new(), density: 1.0 }
    }
}

impl StorePictures {
    /// The picture of `file` came as `bytes`; none when it cannot be read.
    pub fn came(&mut self, file: &str, bytes: &[u8]) {
        let read = image::load_from_memory(bytes).map(image::DynamicImage::into_rgba8).ok();
        self.came.insert(file.to_owned(), read);
    }

    /// The page's pixels are `density` of the screen's from now on:
    /// whether that is new, and each picture to be made again for it.
    pub fn set_density(&mut self, density: f32) -> bool {
        let new = (self.density - density).abs() > f32::EPSILON;
        if new {
            self.density = density;
            self.shown.clear();
        }
        new
    }
}

/// `picture` as it looks best `width` of the screen's pixels wide: made
/// smaller with care, never larger.
fn sized(picture: &image::RgbaImage, width: u32) -> image::RgbaImage {
    if width >= picture.width() {
        return picture.clone();
    }
    let height = picture.height() as f32 * width as f32 / picture.width() as f32;
    let height = (height.round() as u32).max(1);
    image::imageops::resize(picture, width.max(1), height, FilterType::CatmullRom)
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
        let Some(came) = self.store_pictures.came.get(&file) else {
            if self.requests.store.len() < MAX_ASKS {
                // Asked for once: there, but not come, until it is given.
                self.store_pictures.came.insert(file.clone(), None);
                self.requests.store.push(StoreAsk::Picture(file));
            }
            return Ok(None);
        };
        let key = (file, width.min(MAX_WIDTH));
        if let Some(handle) = self.store_pictures.shown.get(&key) {
            return Ok(Some(*handle));
        }
        let Some(picture) = came else {
            return Ok(None);
        };
        let wide = (key.1 as f32 * self.store_pictures.density).round() as u32;
        let handle = bitmap(sized(picture, wide)).map(|bitmap| self.images.insert(bitmap)).ok();
        if let Some(handle) = handle {
            self.store_pictures.shown.insert(key, handle);
        }
        Ok(handle)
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
        assert_eq!(state.show("a.png".into(), 2).unwrap(), None);
        assert_eq!(state.show("a.png".into(), 2).unwrap(), None);
        assert_eq!(state.requests.store, [StoreAsk::Picture("a.png".into())]);
        state.store_pictures.came("a.png", &png());
        let small = state.show("a.png".into(), 2).unwrap().unwrap();
        assert_eq!(state.images.size(small), Some((2.0, 1.0)));
        assert_eq!(state.show("a.png".into(), 2).unwrap(), Some(small));
        assert!(state.store_pictures.set_density(2.0));
        let sharp = state.show("a.png".into(), 2).unwrap().unwrap();
        assert_eq!(state.images.size(sharp), Some((4.0, 2.0)));
        let whole = state.show("a.png".into(), 100).unwrap().unwrap();
        assert_eq!(state.images.size(whole), Some((8.0, 4.0)), "never larger than it is");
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
