//! Another app opened with something for it (`launch`): what an app asks
//! is the embedder's to do after its update, as `open-app` is; what it is
//! opened with it reads once.

use crate::bindings::bek::phone::launch as wit;
use crate::state::AppState;

/// The longest app name and argument an app may give.
const MAX_NAME: usize = 64;
const MAX_ARGUMENT: usize = 4096;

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
