//! The phone's microphone recorded into a sound file, for an app whose
//! manifest needs `microphone`, and `files` unless it is one of its own. The
//! embedder says whether the device has a microphone, records what the app
//! asks for, a WAV file or a voice message (Ogg Opus) by its name, says how
//! the recording goes on, and once it ended how long it is.

use std::fs;
use std::path::PathBuf;

use crate::bindings::bek::phone::recorder;
use crate::state::AppState;

/// A recording as it goes on: how long it is, its pauses left out, whether
/// it is held, and how loud what is heard now is, of 100.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Recording {
    pub ms: u32,
    pub paused: bool,
    pub loudness: u32,
}

/// What an app asked of the microphone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecorderAsk {
    /// A recording begun, into the file here: WAV or Ogg Opus, as it is named.
    Start(PathBuf),
    Pause,
    Resume,
    Stop,
}

/// The microphone as an app has it: whether there is one, its recording,
/// and the length of the one that ended, until it hears of it.
#[derive(Debug, Default)]
pub struct RecorderState {
    pub offered: bool,
    pub going: Option<Recording>,
    pub ended: Option<u32>,
}

/// What a recording is kept as, by its file's name: WAV, or Ogg Opus.
const KINDS: [&str; 2] = ["wav", "ogg"];

/// The most asks an app may leave untaken.
const MAX_ASKS: usize = 8;

impl recorder::Host for AppState {
    fn offered(&mut self) -> wasmtime::Result<bool> {
        Ok(self.may_record())
    }

    fn start(&mut self, path: String) -> wasmtime::Result<bool> {
        let free = self.may_record() && self.recorder.going.is_none();
        let place = if free { self.place_for(&path, 0) } else { None };
        let Some(file) = place.filter(|file| !file.exists()) else {
            return Ok(false);
        };
        let made = file.parent().is_some_and(|folder| fs::create_dir_all(folder).is_ok());
        let named = file.extension().is_some_and(|kind| KINDS.iter().any(|known| kind == *known));
        if !made || !named {
            return Ok(false);
        }
        (self.recorder.going, self.recorder.ended) = (Some(Recording::default()), None);
        self.ask_recorder(RecorderAsk::Start(file));
        Ok(true)
    }

    fn pause(&mut self) -> wasmtime::Result<()> {
        self.hold_recording(true);
        Ok(())
    }

    fn resume(&mut self) -> wasmtime::Result<()> {
        self.hold_recording(false);
        Ok(())
    }

    fn stop(&mut self) -> wasmtime::Result<()> {
        if self.recorder.going.is_some() {
            self.ask_recorder(RecorderAsk::Stop);
        }
        Ok(())
    }

    fn now(&mut self) -> wasmtime::Result<Option<recorder::Recording>> {
        Ok(self.recorder.going.map(|Recording { ms, paused, loudness }| recorder::Recording {
            ms,
            paused,
            loudness,
        }))
    }

    fn ended(&mut self) -> wasmtime::Result<Option<u32>> {
        Ok(self.recorder.ended.take())
    }
}

impl AppState {
    fn may_record(&self) -> bool {
        let keeps = self.may("files") || self.shared_at("~/").is_some();
        self.recorder.offered && self.may("microphone") && keeps
    }

    /// Its recording held, or on again: said so to it at once.
    fn hold_recording(&mut self, held: bool) {
        let Some(going) = self.recorder.going.as_mut().filter(|going| going.paused != held) else {
            return;
        };
        going.paused = held;
        self.ask_recorder(if held { RecorderAsk::Pause } else { RecorderAsk::Resume });
    }

    fn ask_recorder(&mut self, ask: RecorderAsk) {
        if self.requests.recorder.len() < MAX_ASKS {
            self.requests.recorder.push(ask);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calls::tests::state;
    use crate::files::Shared;

    #[test]
    fn an_app_records_only_with_a_microphone_it_may_use() {
        let folder = own_folder();
        let started = |needs: &[&str], offered| {
            let mut app = state(needs);
            app.shared = Shared::new(Some(folder.clone()));
            app.recorder.offered = offered;
            recorder::Host::start(&mut app, "Documents/Notes/a.wav".to_owned()).unwrap()
        };
        assert!(started(&["microphone", "files"], true));
        assert!(!started(&["files"], true) && !started(&["microphone"], true));
        assert!(!started(&["microphone", "files"], false), "the phone has none");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_recording_is_held_goes_on_and_ends_once() {
        let folder = own_folder();
        let mut app = state(&["microphone", "files"]);
        app.shared = Shared::new(Some(folder.clone()));
        app.recorder.offered = true;
        let start = |app: &mut AppState, path: &str| recorder::Host::start(app, path.to_owned());
        assert!(!start(&mut app, "a.mp3").unwrap(), "only WAV and Ogg Opus are made");
        assert!(start(&mut app, "a.ogg").unwrap() && !start(&mut app, "b.wav").unwrap());
        for _ in 0..2 {
            recorder::Host::pause(&mut app).unwrap();
        }
        assert!(recorder::Host::now(&mut app).unwrap().is_some_and(|now| now.paused));
        recorder::Host::resume(&mut app).unwrap();
        recorder::Host::stop(&mut app).unwrap();
        let (file, asked) = (folder.join("a.ogg"), std::mem::take(&mut app.requests.recorder));
        let once = [RecorderAsk::Start(file), RecorderAsk::Pause, RecorderAsk::Resume];
        assert_eq!((&asked[..3], &asked[3..]), (&once[..], &[RecorderAsk::Stop][..]));
        (app.recorder.going, app.recorder.ended) = (None, Some(1500));
        let ended = [(); 2].map(|()| recorder::Host::ended(&mut app).unwrap());
        assert_eq!(ended, [Some(1500), None]);
        fs::remove_dir_all(folder).unwrap();
    }

    /// A folder of this test's own.
    fn own_folder() -> PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static NTH: AtomicU32 = AtomicU32::new(0);
        let nth = NTH.fetch_add(1, Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("bek-rec-{}-{nth}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        folder
    }
}
