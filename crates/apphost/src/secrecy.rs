//! What an app keeps out of pictures of the screen (`secrecy`): its page, for
//! as long as it says so. The app only says it; the embedder leaves it out of
//! its screenshots, its recordings and the cards of the apps open.

use crate::bindings::bek::phone::secrecy as wit;
use crate::state::AppState;

/// Whether an app's page may be in a picture of the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Secrecy {
    /// The device leaves none out: it may.
    #[default]
    NotOffered,
    Pictured,
    Hidden,
}

impl Secrecy {
    /// As an app starts, on a device that leaves hidden pages out, or not.
    #[must_use]
    pub fn begun(offered: bool) -> Self {
        if offered { Self::Pictured } else { Self::NotOffered }
    }
}

impl wit::Host for AppState {
    fn offered(&mut self) -> wasmtime::Result<bool> {
        Ok(self.secrecy != Secrecy::NotOffered)
    }

    fn hide(&mut self, on: bool) -> wasmtime::Result<()> {
        if self.secrecy != Secrecy::NotOffered {
            self.secrecy = if on { Secrecy::Hidden } else { Secrecy::Pictured };
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calls::tests::state;

    #[test]
    fn a_page_may_be_pictured_until_its_app_says_not() {
        let mut app = state(&[]);
        wit::Host::hide(&mut app, true).unwrap();
        assert_eq!(app.secrecy, Secrecy::NotOffered, "the device has no such thing");
        assert!(!wit::Host::offered(&mut app).unwrap());
        app.secrecy = Secrecy::begun(true);
        assert!(wit::Host::offered(&mut app).unwrap());
        wit::Host::hide(&mut app, true).unwrap();
        assert_eq!(app.secrecy, Secrecy::Hidden);
        wit::Host::hide(&mut app, false).unwrap();
        assert_eq!(app.secrecy, Secrecy::Pictured);
    }
}
