//! The device's clipboard, written (`clipboard`): what an app copies is the
//! embedder's to put there after the app's update, as `open-app` is; only
//! while the app answers its page's events, so that a person's tap or key
//! is behind every copy, never an app working from behind.

use crate::bindings::bek::phone::clipboard as wit;
use crate::state::AppState;

/// The most an app may copy at once.
pub const MAX_COPIED: usize = 64 << 10;

/// What an app copied: its text, and whether it is a secret, to be taken
/// off the clipboard again after a while.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Copied {
    pub text: String,
    pub secret: bool,
}

impl wit::Host for AppState {
    fn copy(&mut self, text: String, secret: bool) -> wasmtime::Result<bool> {
        let taken = self.answering && text.len() <= MAX_COPIED;
        if taken {
            self.requests.copied = Some(Copied { text, secret });
        }
        Ok(taken)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calls::tests::state;

    #[test]
    fn a_copy_is_taken_while_the_app_answers_its_page_and_never_from_behind() {
        let mut app = state(&[]);
        assert!(!wit::Host::copy(&mut app, "s3cret".to_owned(), true).unwrap(), "from behind");
        assert_eq!(app.requests.copied, None);
        app.answering = true;
        assert!(wit::Host::copy(&mut app, "s3cret".to_owned(), true).unwrap());
        let copied = Copied { text: "s3cret".to_owned(), secret: true };
        assert_eq!(app.requests.copied, Some(copied));
        assert!(!wit::Host::copy(&mut app, "x".repeat(MAX_COPIED + 1), false).unwrap());
    }
}
