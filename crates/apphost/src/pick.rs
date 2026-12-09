//! Files the person picks themselves (`pick`): what an app asks is the
//! embedder's to show — its device's own picker — after the app's update,
//! as `open-app` is; the embedder reads or writes the file the person
//! picks, and hands back what became of it, which the app reads once. An
//! embedder with no picker says so in its [`crate::Setup`], and the app's
//! asks are refused at once.

use std::collections::HashMap;

use crate::bindings::bek::phone::pick as wit;
use crate::state::AppState;

/// The most a file picked to open, or data to save, may hold.
pub const MAX_PICKED: usize = 64 << 20;
/// The most types a picker is asked to show, and the longest name.
const MAX_TYPES: usize = 32;
const MAX_NAME: usize = 255;
/// The most answers kept that the app has not read.
const MAX_ANSWERS: usize = 16;

/// What an app asked of the device's picker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PickAsk {
    /// A file to open, of `types` (MIME types, or endings: `.txt`); of any
    /// type for none.
    Open { id: u32, types: Vec<String> },
    /// A place to save `data`, `name` the name to suggest.
    Save { id: u32, name: String, data: Vec<u8> },
}

impl PickAsk {
    /// The picker's number, which its answer is given by.
    #[must_use]
    pub fn id(&self) -> u32 {
        match self {
            Self::Open { id, .. } | Self::Save { id, .. } => *id,
        }
    }
}

/// What became of a picker, as the embedder says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Picked {
    /// The file the person picked to open: its name, no folder, and what
    /// it holds (at most [`MAX_PICKED`]).
    Opened { name: String, data: Vec<u8> },
    /// The name the data was saved under, no folder.
    Saved(String),
    /// The person closed the picker without picking.
    Cancelled,
    /// The file could not be read or written: why.
    Failed(String),
}

/// An app's pickers: whether the device has one, the one open, and the
/// answers it has not read.
#[derive(Debug, Default)]
pub struct Picks {
    pub offered: bool,
    last: u32,
    open: Option<u32>,
    answers: HashMap<u32, Picked>,
}

impl Picks {
    /// A new picker's number, when one may open now.
    fn begin(&mut self) -> Option<u32> {
        if !self.offered || self.open.is_some() {
            return None;
        }
        self.last = self.last.checked_add(1).unwrap_or(1);
        self.open = Some(self.last);
        self.open
    }

    /// What became of the picker `id`, kept for the app: whether it was
    /// the one open.
    pub fn answer(&mut self, id: u32, picked: Picked) -> bool {
        if self.open != Some(id) {
            return false;
        }
        self.open = None;
        if self.answers.len() >= MAX_ANSWERS {
            self.answers.clear();
        }
        self.answers.insert(id, picked);
        true
    }
}

impl wit::Host for AppState {
    fn open(&mut self, types: Vec<String>) -> wasmtime::Result<u32> {
        let lawful = types.len() <= MAX_TYPES && types.iter().all(|kind| kind.len() <= MAX_NAME);
        let Some(id) = lawful.then(|| self.picks.begin()).flatten() else {
            return Ok(0);
        };
        self.requests.pick.push(PickAsk::Open { id, types });
        Ok(id)
    }

    fn save(&mut self, name: String, data: Vec<u8>) -> wasmtime::Result<u32> {
        let lawful = name.len() <= MAX_NAME && data.len() <= MAX_PICKED;
        let Some(id) = lawful.then(|| self.picks.begin()).flatten() else {
            return Ok(0);
        };
        self.requests.pick.push(PickAsk::Save { id, name, data });
        Ok(id)
    }

    fn answer(&mut self, id: u32) -> wasmtime::Result<Option<wit::Picked>> {
        Ok(self.picks.answers.remove(&id).map(|picked| match picked {
            Picked::Opened { name, data } => wit::Picked::Opened(wit::PickedFile { name, data }),
            Picked::Saved(name) => wit::Picked::Saved(name),
            Picked::Cancelled => wit::Picked::Cancelled,
            Picked::Failed(why) => wit::Picked::Failed(why),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calls::tests::state;

    #[test]
    fn a_picker_opens_one_at_a_time_and_its_answer_is_read_once() {
        let mut app = state(&[]);
        app.picks.offered = true;
        let id = wit::Host::open(&mut app, vec!["text/plain".to_owned()]).unwrap();
        assert_eq!(id, 1);
        assert_eq!(wit::Host::save(&mut app, "a.txt".to_owned(), vec![1]).unwrap(), 0, "one open");
        let asked = std::mem::take(&mut app.requests.pick);
        assert_eq!(asked, [PickAsk::Open { id, types: vec!["text/plain".to_owned()] }]);
        assert!(wit::Host::answer(&mut app, id).unwrap().is_none(), "still picking");
        assert!(!app.picks.answer(7, Picked::Cancelled), "no such picker");
        let opened = Picked::Opened { name: "a.txt".to_owned(), data: b"hi".to_vec() };
        assert!(app.picks.answer(id, opened));
        let answer = wit::Host::answer(&mut app, id).unwrap();
        assert!(
            matches!(&answer, Some(wit::Picked::Opened(file)) if file.name == "a.txt" && file.data == b"hi"),
            "{answer:?}"
        );
        assert!(wit::Host::answer(&mut app, id).unwrap().is_none(), "said once");
        let saved = wit::Host::save(&mut app, "b.txt".to_owned(), vec![2]).unwrap();
        assert_eq!(saved, 2, "the next may open");
    }

    #[test]
    fn a_device_with_no_picker_and_an_ask_too_large_open_none() {
        let mut app = state(&[]);
        assert_eq!(wit::Host::open(&mut app, Vec::new()).unwrap(), 0);
        app.picks.offered = true;
        let huge = vec![0; MAX_PICKED + 1];
        assert_eq!(wit::Host::save(&mut app, "a".to_owned(), huge).unwrap(), 0);
        let types = vec!["text/plain".to_owned(); MAX_TYPES + 1];
        assert_eq!(wit::Host::open(&mut app, types).unwrap(), 0);
        assert_eq!(app.requests.pick, []);
    }
}
