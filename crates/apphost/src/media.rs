//! Sound and video an app plays from the shared files, for an app whose
//! manifest needs `files`. The phone plays one song at a time for all its
//! apps, as Android's media playback does: the embedder says what plays,
//! and an app asks to play, pause, seek or stop. A video plays into a
//! picture of the app's, put in place frame by frame as the embedder
//! decodes it, as the camera's view is.

use render::Bitmap;

use crate::bindings::bek::phone::{audio, video};
use crate::state::AppState;

/// What plays on the phone's speaker, as the embedder says it: the song's
/// path in the shared files, whether it is paused, how far into it it is
/// and how long it is, in ms; and, once nothing plays, whether what did
/// played to its end.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AudioView {
    pub playing: Option<String>,
    pub paused: bool,
    pub position_ms: u32,
    pub duration_ms: u32,
    pub ended: bool,
}

/// What an app asked of the phone's sound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AudioAsk {
    /// The song at the path played from its start.
    Play(String),
    Stop,
    Pause,
    Resume,
    /// What plays moved to so many ms into it.
    Seek(u32),
}

/// What the person asked for on their headphones, for the app whose song
/// plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skip {
    Next,
    Previous,
}

/// What an app asked of its video.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VideoAsk {
    /// The video at the path played from its start.
    Play(String),
    Stop,
}

/// An app's video: the picture it plays into, and whether it plays.
#[derive(Debug, Default)]
pub struct VideoState {
    pub view: Option<u32>,
    pub playing: bool,
}

/// The most asks an app may leave untaken.
const MAX_ASKS: usize = 16;
/// A video's picture before its first frame: black, as wide as a frame is
/// to its height.
const FIRST: (u32, u32) = (16, 9);

impl audio::Host for AppState {
    fn play(&mut self, path: String) -> wasmtime::Result<bool> {
        if !self.is_shared_file(&path) {
            return Ok(false);
        }
        self.ask_audio(AudioAsk::Play(path));
        Ok(true)
    }

    fn stop(&mut self) -> wasmtime::Result<()> {
        self.ask_audio(AudioAsk::Stop);
        Ok(())
    }

    fn playing(&mut self) -> wasmtime::Result<Option<String>> {
        Ok(self.heard().and_then(|audio| audio.playing.clone()))
    }

    fn pause(&mut self) -> wasmtime::Result<()> {
        self.ask_audio(AudioAsk::Pause);
        Ok(())
    }

    fn resume(&mut self) -> wasmtime::Result<()> {
        self.ask_audio(AudioAsk::Resume);
        Ok(())
    }

    fn paused(&mut self) -> wasmtime::Result<bool> {
        Ok(self.heard().is_some_and(|audio| audio.paused))
    }

    fn ended(&mut self) -> wasmtime::Result<bool> {
        Ok(self.heard().is_some_and(|audio| audio.ended))
    }

    fn position(&mut self) -> wasmtime::Result<u32> {
        Ok(self.heard().map_or(0, |audio| audio.position_ms))
    }

    fn duration(&mut self) -> wasmtime::Result<u32> {
        Ok(self.heard().map_or(0, |audio| audio.duration_ms))
    }

    fn seek(&mut self, ms: u32) -> wasmtime::Result<()> {
        self.ask_audio(AudioAsk::Seek(ms));
        Ok(())
    }

    fn skipped(&mut self) -> wasmtime::Result<Option<audio::Skip>> {
        Ok(self.skips.pop_front().map(|skip| match skip {
            Skip::Next => audio::Skip::Next,
            Skip::Previous => audio::Skip::Previous,
        }))
    }
}

impl video::Host for AppState {
    fn play(&mut self, path: String) -> wasmtime::Result<()> {
        if !self.is_shared_file(&path) || self.requests.video.len() >= MAX_ASKS {
            return Ok(());
        }
        if self.video.view.is_none() {
            let (width, height) = FIRST;
            let black = [0, 0, 0, 255].repeat((width * height) as usize);
            let first = Bitmap::from_rgba(width, height, black);
            self.video.view = first.map(|first| self.images.insert(first));
        }
        self.video.playing = true;
        self.requests.video.push(VideoAsk::Play(path));
        Ok(())
    }

    fn view(&mut self) -> wasmtime::Result<Option<u32>> {
        Ok(self.video.view)
    }

    fn playing(&mut self) -> wasmtime::Result<bool> {
        Ok(self.video.playing)
    }

    fn stop(&mut self) -> wasmtime::Result<()> {
        if self.video.playing && self.requests.video.len() < MAX_ASKS {
            self.video.playing = false;
            self.requests.video.push(VideoAsk::Stop);
        }
        Ok(())
    }
}

impl AppState {
    /// Whether `path` is a file of the shared files the app may read.
    fn is_shared_file(&self, path: &str) -> bool {
        self.shared_at(path).is_some_and(|file| file.is_file())
    }

    /// What plays, for an app that may hear of it.
    fn heard(&self) -> Option<&AudioView> {
        self.may("files").then_some(&self.audio)
    }

    /// Next or Previous asked for on the headphones, for the app to take.
    pub(crate) fn skip(&mut self, skip: Skip) {
        if self.may("files") && self.skips.len() < MAX_ASKS {
            self.skips.push_back(skip);
        }
    }

    fn ask_audio(&mut self, ask: AudioAsk) {
        if self.may("files") && self.requests.audio.len() < MAX_ASKS {
            self.requests.audio.push(ask);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::audio::Host as _;
    use super::*;
    use crate::calls::tests::state;

    #[test]
    fn what_was_asked_on_the_headphones_is_taken_once_in_order() {
        let mut state = state(&["files"]);
        state.skip(Skip::Next);
        state.skip(Skip::Previous);
        assert!(matches!(state.skipped().unwrap(), Some(audio::Skip::Next)));
        assert!(matches!(state.skipped().unwrap(), Some(audio::Skip::Previous)));
        assert!(state.skipped().unwrap().is_none());
    }
}
