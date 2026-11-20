//! The phone's store as its Store app sees it (`store`): what the phone
//! gave the app of its repository, and what the app asked, for the phone
//! to take after the app's update. Only for an app whose manifest needs
//! store: another sees nothing listed, and asks in vain.

use crate::bindings::bek::phone::store::{self, Host, Listing};
use crate::state::AppState;

/// The most asks an app may leave untaken, and the longest name in one.
const MAX_ASKS: usize = 16;
const MAX_NAME: usize = 64;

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
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoreView {
    pub listings: Vec<Listed>,
    pub activity: Activity,
    /// Why what was last asked went wrong, if it did.
    pub failure: Option<String>,
}

/// What the Store app asked of the phone's store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreAsk {
    Refresh,
    Install(String),
    Uninstall(String),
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
}

fn listing(listed: Listed) -> Listing {
    let Listed { name, title, about, version, installed, needs, network, size } = listed;
    Listing { name, title, about, version, installed, needs, network, size }
}
