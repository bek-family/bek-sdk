//! Web pages in an app (`web`): what a browser asks of the phone's web
//! engine, which its embedder runs in a process of its own, and the tabs as
//! they are, given to it. The tab it shows is drawn by the embedder in the
//! place of its page's `x-web`.

use crate::bindings::bek::phone::web as wit;
use crate::state::AppState;

/// A tab, as the app sees it.
pub use crate::bindings::bek::phone::web::Tab as WebTab;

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
}

/// The most tabs an app may have, and the longest address.
const MAX_TABS: usize = 32;
const MAX_ADDRESS: usize = 32 << 10;
/// The most it may ask in one update.
const MAX_ASKS: usize = 64;

/// What the host keeps of an app's tabs.
#[derive(Debug, Default)]
pub struct WebState {
    /// Whether the phone has a web engine.
    pub engine: bool,
    pub tabs: Vec<WebTab>,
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
        });
        self.last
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
    fn each_tab_has_a_number_of_its_own() {
        let mut web = WebState::default();
        let first = web.opened("https://kun.uz".to_owned());
        web.tabs.clear();
        assert_ne!(web.opened("https://kun.uz".to_owned()), first);
    }
}
