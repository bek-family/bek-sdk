//! Another app opened with something for it (`launch`): what an app asks
//! is the embedder's to do after its update, as `open-app` is; what it is
//! opened with it reads once. A link to the web tapped on an app's page is
//! the embedder's to open too.

use crate::bindings::bek::phone::launch as wit;
use crate::state::AppState;

/// The longest app name and argument an app may give.
const MAX_NAME: usize = 64;
pub const MAX_ARGUMENT: usize = 4096;

/// Whether a link to `address` is one to the web, no longer than an app may
/// be opened with.
pub fn is_web(address: &str) -> bool {
    let starts = |scheme: &str| {
        address.get(..scheme.len()).is_some_and(|start| start.eq_ignore_ascii_case(scheme))
    };
    (starts("https://") || starts("http://")) && address.len() <= MAX_ARGUMENT
}

impl wit::Host for AppState {
    fn open(&mut self, name: String, argument: String) -> wasmtime::Result<()> {
        if !name.is_empty() && name.len() <= MAX_NAME && argument.len() <= MAX_ARGUMENT {
            self.requests.open = Some(name);
            self.requests.open_argument = Some(argument);
        }
        Ok(())
    }

    fn argument(&mut self) -> wasmtime::Result<Option<String>> {
        Ok(self.argument.take())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_to_the_web_is_one_and_no_other_is() {
        assert!(is_web("https://example.com/a?b=c") && is_web("HTTP://example.com"));
        for other in ["", "example.com", "file:///data", "javascript:x()", "tel:+998", "https:/a"] {
            assert!(!is_web(other), "{other}");
        }
        assert!(!is_web(&["https://", &"a".repeat(MAX_ARGUMENT)].concat()), "too long");
    }
}
