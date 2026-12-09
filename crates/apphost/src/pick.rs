//! Files the person picks themselves (`pick`): what an app asks is the
//! embedder's to show — its device's own picker — after the app's update,
//! as `open-app` is; the embedder reads or writes the file the person
//! picks, or copies the files they pick into the app's shared folder
//! ([`copy_into`]), and hands back what became of it, which the app reads
//! once. An embedder with no picker says so in its [`crate::Setup`], and
//! the app's asks are refused at once.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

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
    /// Files of `types`, as many as the person picks, each copied into
    /// `folder` (one of the shared folders, or under one) by
    /// [`copy_into`].
    CopyIn { id: u32, types: Vec<String>, folder: PathBuf },
}

impl PickAsk {
    /// The picker's number, which its answer is given by.
    #[must_use]
    pub fn id(&self) -> u32 {
        match self {
            Self::Open { id, .. } | Self::Save { id, .. } | Self::CopyIn { id, .. } => *id,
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
    /// The files copied in, by the names their copies were given.
    Copied(Vec<String>),
    /// The person closed the picker without picking.
    Cancelled,
    /// A file could not be read, written or copied: why.
    Failed(String),
}

/// An app's pickers: whether the device has one, the one open (and
/// whether it copies in), and the answers the app has not read.
#[derive(Debug, Default)]
pub struct Picks {
    pub offered: bool,
    last: u32,
    open: Option<(u32, bool)>,
    answers: HashMap<u32, (bool, Picked)>,
}

impl Picks {
    /// A new picker's number, when one may open now; `copies` when it
    /// copies files in.
    fn begin(&mut self, copies: bool) -> Option<u32> {
        if !self.offered || self.open.is_some() {
            return None;
        }
        self.last = self.last.checked_add(1).unwrap_or(1);
        self.open = Some((self.last, copies));
        Some(self.last)
    }

    /// What became of the picker `id`, kept for the app: whether it was
    /// the one open.
    pub fn answer(&mut self, id: u32, picked: Picked) -> bool {
        let Some((open, copies)) = self.open.filter(|(open, _)| *open == id) else {
            return false;
        };
        self.open = None;
        if self.answers.len() >= MAX_ANSWERS {
            self.answers.clear();
        }
        self.answers.insert(open, (copies, picked));
        true
    }

    /// The answer to the picker `id`, if it is one that `copies` (or not)
    /// and has come.
    fn take(&mut self, id: u32, copies: bool) -> Option<Picked> {
        let kind = self.answers.get(&id).map(|(kind, _)| *kind);
        (kind == Some(copies)).then(|| self.answers.remove(&id).map(|(_, picked)| picked))?
    }
}

/// The file at `source` copied into `folder` under its own name, `name`
/// (without the dots it may start with), or the first free one of
/// "name (2).ext", "name (3).ext"…: the name its copy has.
///
/// # Errors
///
/// When it cannot be read, or the copy written.
pub fn copy_into(source: &Path, folder: &Path, name: &str) -> io::Result<String> {
    let name = name.trim_start_matches('.').replace('/', "_");
    let name = if name.trim().is_empty() { "file".to_owned() } else { name };
    let (stem, ending) = match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name.as_str(), ""),
    };
    let mut free = name.clone();
    let mut number = 1;
    while folder.join(&free).exists() {
        number += 1;
        free = format!("{stem} ({number}){ending}");
    }
    let part = folder.join(format!(".{free}.part"));
    std::fs::copy(source, &part)
        .and_then(|_| std::fs::rename(&part, folder.join(&free)))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&part);
        })?;
    Ok(free)
}

impl wit::Host for AppState {
    fn open(&mut self, types: Vec<String>) -> wasmtime::Result<u32> {
        let Some(id) = lawful(&types).then(|| self.picks.begin(false)).flatten() else {
            return Ok(0);
        };
        self.requests.pick.push(PickAsk::Open { id, types });
        Ok(id)
    }

    fn save(&mut self, name: String, data: Vec<u8>) -> wasmtime::Result<u32> {
        let fits = name.len() <= MAX_NAME && data.len() <= MAX_PICKED;
        let Some(id) = fits.then(|| self.picks.begin(false)).flatten() else {
            return Ok(0);
        };
        self.requests.pick.push(PickAsk::Save { id, name, data });
        Ok(id)
    }

    fn answer(&mut self, id: u32) -> wasmtime::Result<Option<wit::Picked>> {
        Ok(self.picks.take(id, false).map(|picked| match picked {
            Picked::Opened { name, data } => wit::Picked::Opened(wit::PickedFile { name, data }),
            Picked::Saved(name) => wit::Picked::Saved(name),
            Picked::Copied(_) | Picked::Cancelled => wit::Picked::Cancelled,
            Picked::Failed(why) => wit::Picked::Failed(why),
        }))
    }

    fn offered(&mut self) -> wasmtime::Result<bool> {
        Ok(self.picks.offered)
    }

    fn copy_in(&mut self, types: Vec<String>, path: String) -> wasmtime::Result<u32> {
        let folder = (self.may("files") && !path.is_empty() && lawful(&types))
            .then(|| self.shared.at(&path))
            .flatten()
            .filter(|folder| folder.is_dir());
        let Some((folder, id)) = folder.and_then(|folder| Some((folder, self.picks.begin(true)?)))
        else {
            return Ok(0);
        };
        self.requests.pick.push(PickAsk::CopyIn { id, types, folder });
        Ok(id)
    }

    fn copied(&mut self, id: u32) -> wasmtime::Result<Option<Result<Vec<String>, String>>> {
        Ok(self.picks.take(id, true).map(|picked| match picked {
            Picked::Copied(names) => Ok(names),
            Picked::Failed(why) => Err(why),
            Picked::Opened { .. } | Picked::Saved(_) | Picked::Cancelled => Ok(Vec::new()),
        }))
    }
}

/// Whether `types` are few enough, each short enough, to show.
fn lawful(types: &[String]) -> bool {
    types.len() <= MAX_TYPES && types.iter().all(|kind| kind.len() <= MAX_NAME)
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
        assert!(wit::Host::copied(&mut app, id).unwrap().is_none(), "no copying's");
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
        assert!(!wit::Host::offered(&mut app).unwrap());
        assert_eq!(wit::Host::open(&mut app, Vec::new()).unwrap(), 0);
        app.picks.offered = true;
        assert!(wit::Host::offered(&mut app).unwrap());
        let huge = vec![0; MAX_PICKED + 1];
        assert_eq!(wit::Host::save(&mut app, "a".to_owned(), huge).unwrap(), 0);
        let types = vec!["text/plain".to_owned(); MAX_TYPES + 1];
        assert_eq!(wit::Host::open(&mut app, types).unwrap(), 0);
        assert_eq!(app.requests.pick, []);
    }

    #[test]
    fn files_are_copied_into_a_shared_folder_under_free_names() {
        let root = std::env::temp_dir().join(format!("bek-pick-{}", std::process::id()));
        std::fs::create_dir_all(root.join("Music")).unwrap();
        std::fs::write(root.join("Music/song.mp3"), b"old").unwrap();
        let mut app = state(&["files"]);
        app.shared = crate::files::Shared::new(Some(root.clone()));
        app.picks.offered = true;
        assert_eq!(wit::Host::copy_in(&mut app, Vec::new(), String::new()).unwrap(), 0, "the top");
        assert_eq!(wit::Host::copy_in(&mut app, Vec::new(), "Nowhere".into()).unwrap(), 0);
        let id = wit::Host::copy_in(&mut app, vec!["audio/*".into()], "Music".into()).unwrap();
        let asked = std::mem::take(&mut app.requests.pick);
        let [PickAsk::CopyIn { folder, .. }] = &asked[..] else { panic!("{asked:?}") };
        let source = root.join("song.mp3");
        std::fs::write(&source, b"new").unwrap();
        let names: Vec<String> =
            (0..2).map(|_| copy_into(&source, folder, ".song.mp3").unwrap()).collect();
        assert_eq!(names, ["song (2).mp3", "song (3).mp3"]);
        assert_eq!(std::fs::read(root.join("Music/song (3).mp3")).unwrap(), b"new");
        assert!(app.picks.answer(id, Picked::Copied(names.clone())));
        assert!(wit::Host::answer(&mut app, id).unwrap().is_none(), "no picker's of one file");
        assert_eq!(wit::Host::copied(&mut app, id).unwrap(), Some(Ok(names)));
        let mut stranger = state(&[]);
        stranger.shared = crate::files::Shared::new(Some(root.clone()));
        stranger.picks.offered = true;
        assert_eq!(wit::Host::copy_in(&mut stranger, Vec::new(), "Music".into()).unwrap(), 0);
        let _ = std::fs::remove_dir_all(root);
    }
}
