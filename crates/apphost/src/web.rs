//! Web pages in an app (`web`): what a browser asks of the phone's web
//! engine, which its embedder runs in a process of its own, and the tabs as
//! they are, given to it. The tab it shows is drawn by the embedder in the
//! place of its page's `x-web`.

use crate::bindings::bek::phone::web as wit;
use crate::state::AppState;

/// A tab, and a file downloaded, as the app sees them.
pub use crate::bindings::bek::phone::web::{
    Download as WebDownload, DownloadState, Look, Tab as WebTab,
};
use render::Bitmap;

/// What an app asked of the web engine, a tab by its number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WebAsk {
    /// A new tab at an address; or one already open taken to another.
    Open(u32, String),
    Load(u32, String),
    Back(u32),
    Forward(u32),
    Reload(u32),
    Stop(u32),
    Close(u32),
    /// The tab shown in its page's `x-web`; none while it shows none.
    Show(Option<u32>),
    /// Its page for computers, or for phones.
    Desktop(u32, bool),
    /// Words looked for in its page.
    Find(u32, String, Look),
    /// A file downloaded, as the tab's page would have it.
    Download(u32, String),
    /// A download given up, or no longer listed.
    ForgetDownload(u32),
    ForgetSites,
}

/// The most tabs an app may have, and the longest address.
const MAX_TABS: usize = 32;
const MAX_ADDRESS: usize = 32 << 10;
/// The most downloads listed: the oldest that ended make way.
const MAX_DOWNLOADS: usize = 100;
/// The longest words looked for in a page.
const MAX_WORDS: usize = 1 << 10;
/// The most it may ask in one update.
const MAX_ASKS: usize = 64;

/// What the host keeps of an app's tabs.
#[derive(Debug, Default)]
pub struct WebState {
    /// Whether the phone has a web engine.
    pub engine: bool,
    pub tabs: Vec<WebTab>,
    pub downloads: Vec<WebDownload>,
    /// The tabs' pictures, by their tabs' numbers.
    pictures: Vec<(u32, u32)>,
    /// The number of its last tab: each one's is new.
    last: u32,
}

impl WebState {
    /// A new tab at `address`, as it is until the engine says more: its
    /// number.
    pub fn opened(&mut self, address: String) -> u32 {
        self.last += 1;
        self.tabs.push(WebTab {
            id: self.last,
            address,
            title: String::new(),
            loading: true,
            progress: 0,
            can_go_back: false,
            can_go_forward: false,
            failed: None,
            desktop: false,
            found: None,
        });
        self.last
    }

    /// What became of a download, a new one or one listed.
    pub fn download_changed(&mut self, download: WebDownload) {
        if let Some(listed) = self.downloads.iter_mut().find(|each| each.id == download.id) {
            *listed = download;
            return;
        }
        if self.downloads.len() >= MAX_DOWNLOADS {
            let ended = |each: &WebDownload| each.state != DownloadState::Coming;
            let oldest = self.downloads.iter().position(ended).unwrap_or(0);
            self.downloads.remove(oldest);
        }
        self.downloads.push(download);
    }
}

/// Whether an app may take a tab to `address`: the web's, never a file of
/// the engine's own.
fn may_go(address: &str) -> bool {
    let web = |scheme: &str| {
        address.get(..scheme.len()).is_some_and(|start| start.eq_ignore_ascii_case(scheme))
    };
    address.len() <= MAX_ADDRESS && (web("https://") || web("http://"))
}

impl AppState {
    fn ask_web(&mut self, ask: WebAsk) {
        if self.may("web") && self.requests.web.len() < MAX_ASKS {
            self.requests.web.push(ask);
        }
    }

    fn has_tab(&self, tab: u32) -> bool {
        self.web.tabs.iter().any(|open| open.id == tab)
    }

    /// How the app's `tab` looks now, for a picture of it.
    pub(crate) fn put_tab_picture(&mut self, tab: u32, picture: Bitmap) {
        if !self.has_tab(tab) {
            return;
        }
        match self.web.pictures.iter().find(|(of, _)| *of == tab) {
            Some((_, kept)) => _ = self.images.replace(*kept, picture),
            None => self.web.pictures.push((tab, self.images.insert(picture))),
        }
    }

    fn drop_tab_picture(&mut self, tab: u32) {
        if let Some(at) = self.web.pictures.iter().position(|(of, _)| *of == tab) {
            self.images.remove(self.web.pictures.swap_remove(at).1);
        }
    }

    /// `ask` asked of `tab`, if it is one of the app's.
    fn ask_tab(&mut self, tab: u32, ask: WebAsk) {
        if self.has_tab(tab) {
            self.ask_web(ask);
        }
    }
}

impl wit::Host for AppState {
    fn available(&mut self) -> wasmtime::Result<bool> {
        Ok(self.may("web") && self.web.engine)
    }

    fn open(&mut self, address: String) -> wasmtime::Result<Option<u32>> {
        let free = self.may("web") && self.web.engine && self.web.tabs.len() < MAX_TABS;
        if !free || !may_go(&address) {
            return Ok(None);
        }
        let tab = self.web.opened(address.clone());
        self.ask_web(WebAsk::Open(tab, address));
        Ok(Some(tab))
    }

    fn load(&mut self, tab: u32, address: String) -> wasmtime::Result<bool> {
        let goes = self.has_tab(tab) && may_go(&address);
        if goes {
            self.ask_web(WebAsk::Load(tab, address));
        }
        Ok(goes)
    }

    fn back(&mut self, tab: u32) -> wasmtime::Result<()> {
        self.ask_tab(tab, WebAsk::Back(tab));
        Ok(())
    }

    fn forward(&mut self, tab: u32) -> wasmtime::Result<()> {
        self.ask_tab(tab, WebAsk::Forward(tab));
        Ok(())
    }

    fn reload(&mut self, tab: u32) -> wasmtime::Result<()> {
        self.ask_tab(tab, WebAsk::Reload(tab));
        Ok(())
    }

    fn stop(&mut self, tab: u32) -> wasmtime::Result<()> {
        self.ask_tab(tab, WebAsk::Stop(tab));
        Ok(())
    }

    fn close(&mut self, tab: u32) -> wasmtime::Result<()> {
        self.ask_tab(tab, WebAsk::Close(tab));
        self.web.tabs.retain(|open| open.id != tab);
        self.drop_tab_picture(tab);
        Ok(())
    }

    fn show(&mut self, tab: Option<u32>) -> wasmtime::Result<()> {
        if tab.is_none_or(|tab| self.has_tab(tab)) {
            self.ask_web(WebAsk::Show(tab));
        }
        Ok(())
    }

    fn tabs(&mut self) -> wasmtime::Result<Vec<WebTab>> {
        Ok(self.web.tabs.clone())
    }

    fn picture(&mut self, tab: u32) -> wasmtime::Result<Option<u32>> {
        Ok(self.web.pictures.iter().find(|(of, _)| *of == tab).map(|(_, picture)| *picture))
    }

    fn set_desktop(&mut self, tab: u32, desktop: bool) -> wasmtime::Result<()> {
        self.ask_tab(tab, WebAsk::Desktop(tab, desktop));
        if let Some(tab) = self.web.tabs.iter_mut().find(|open| open.id == tab) {
            tab.desktop = desktop;
        }
        Ok(())
    }

    fn find(&mut self, tab: u32, words: String, look: Look) -> wasmtime::Result<()> {
        if words.len() > MAX_WORDS {
            return Ok(());
        }
        if words.is_empty()
            && let Some(tab) = self.web.tabs.iter_mut().find(|open| open.id == tab)
        {
            tab.found = None;
        }
        self.ask_tab(tab, WebAsk::Find(tab, words, look));
        Ok(())
    }

    fn save(&mut self, tab: u32, address: String) -> wasmtime::Result<bool> {
        let comes = self.has_tab(tab) && may_go(&address);
        if comes {
            self.ask_web(WebAsk::Download(tab, address));
        }
        Ok(comes)
    }

    fn downloads(&mut self) -> wasmtime::Result<Vec<WebDownload>> {
        Ok(self.web.downloads.clone())
    }

    fn forget_download(&mut self, id: u32) -> wasmtime::Result<()> {
        if self.web.downloads.iter().any(|download| download.id == id) {
            self.ask_web(WebAsk::ForgetDownload(id));
            self.web.downloads.retain(|download| download.id != id);
        }
        Ok(())
    }

    fn forget_sites(&mut self) -> wasmtime::Result<()> {
        self.ask_web(WebAsk::ForgetSites);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tab_goes_to_the_web_only() {
        for address in ["https://kun.uz", "HTTP://example.org/a?b#c"] {
            assert!(may_go(address), "{address}");
        }
        for address in
            ["file:///etc/passwd", "javascript:alert(1)", "", "kun.uz", "data:text/html,a"]
        {
            assert!(!may_go(address), "{address}");
        }
    }

    #[test]
    fn a_download_is_listed_once_and_the_oldest_that_ended_makes_way() {
        let mut web = WebState::default();
        let file = |id, state| WebDownload {
            id,
            name: "song.mp3".to_owned(),
            address: "https://example.org/song.mp3".to_owned(),
            received: 1,
            total: None,
            state,
        };
        web.download_changed(file(1, DownloadState::Coming));
        web.download_changed(file(2, DownloadState::Coming));
        web.download_changed(file(2, DownloadState::Saved));
        assert_eq!(web.downloads.len(), 2);
        for id in 3..=101 {
            web.download_changed(file(id, DownloadState::Coming));
        }
        let listed: Vec<u32> = web.downloads.iter().map(|download| download.id).collect();
        assert!(listed.len() == MAX_DOWNLOADS && listed.contains(&1) && !listed.contains(&2));
    }

    #[test]
    fn each_tab_has_a_number_of_its_own() {
        let mut web = WebState::default();
        let first = web.opened("https://kun.uz".to_owned());
        web.tabs.clear();
        assert_ne!(web.opened("https://kun.uz".to_owned()), first);
    }
}
