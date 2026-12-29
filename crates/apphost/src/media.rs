//! Sound and video an app plays from the shared files, for an app whose
//! manifest needs `files`, or from its own files (`~/…`), which then is all
//! it has to do with what plays. The phone plays one song at a time for all its
//! apps, as Android's media playback does: the embedder says what plays,
//! and an app asks to play, pause, seek or stop. A video plays into a
//! picture of the app's, put in place frame by frame as the embedder
//! decodes it, as the camera's view is.

use std::time::Duration;

use render::Bitmap;

use crate::bindings::bek::phone::{audio, video};
use crate::films::Known;
use crate::private::own_path;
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
    /// How loud it plays, in percent.
    pub volume: u8,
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
    /// The phone's songs and videos played so loud, in percent.
    Volume(u8),
    /// What plays played so quick from here on, in percent of its own speed
    /// and at its own pitch; the next song is at its own again.
    Speed(u32),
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
    Pause,
    Resume,
    /// The video that plays played so quick from here on, in percent of its
    /// own speed.
    Speed(u32),
    /// The video that plays moved to so many ms into it.
    Seek(u32),
    /// The video that plays not heard, or heard again.
    Mute(bool),
}

/// Where an app's video is, as the embedder says it: whether it is paused,
/// how far into it it is and how long it is, in ms, 0 while that is not
/// known.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VideoClock {
    pub paused: bool,
    pub position_ms: u32,
    pub duration_ms: u32,
}

/// An app's video: the picture it plays into, whether it plays, and where
/// it is.
#[derive(Debug, Default)]
pub struct VideoState {
    pub view: Option<u32>,
    /// Whether a frame of the video asked for last was put there.
    pub seen: bool,
    pub playing: bool,
    pub clock: VideoClock,
}

/// The most asks an app may leave untaken.
const MAX_ASKS: usize = 16;
/// The slowest and the quickest a song or a video plays, in percent of its
/// own speed.
const SPEEDS: (u32, u32) = (50, 200);
/// A video's picture before its first frame: black, as wide as a frame is
/// to its height.
const FIRST: (u32, u32) = (16, 9);

impl audio::Host for AppState {
    fn play(&mut self, path: String) -> wasmtime::Result<bool> {
        if !self.is_shared_file(&path) {
            return Ok(false);
        }
        self.sounded |= own_path(&path).is_some();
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

    fn speed(&mut self, percent: u32) -> wasmtime::Result<()> {
        self.ask_audio(AudioAsk::Speed(percent.clamp(SPEEDS.0, SPEEDS.1)));
        Ok(())
    }

    fn volume(&mut self) -> wasmtime::Result<u32> {
        Ok(self.heard().map_or(0, |audio| u32::from(audio.volume)))
    }

    fn set_volume(&mut self, percent: u32) -> wasmtime::Result<()> {
        let percent = percent.min(100) as u8;
        // Only for what the person did: an app does not grow loud by
        // itself.
        if self.answering {
            self.ask_audio(AudioAsk::Volume(percent));
        }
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
        (self.video.playing, self.video.clock) = (true, VideoClock::default());
        self.video.seen = false;
        self.requests.video.push(VideoAsk::Play(path));
        Ok(())
    }

    fn dimensions(&mut self, path: String) -> wasmtime::Result<Option<(u32, u32)>> {
        Ok(self.film(&path).map(|film| film.size))
    }

    fn length(&mut self, path: String) -> wasmtime::Result<u32> {
        Ok(self.film(&path).map_or(0, |film| film.length_ms))
    }

    fn view(&mut self) -> wasmtime::Result<Option<u32>> {
        Ok(self.video.view)
    }

    fn seen(&mut self) -> wasmtime::Result<bool> {
        Ok(self.video.seen)
    }

    fn playing(&mut self) -> wasmtime::Result<bool> {
        Ok(self.video.playing)
    }

    fn stop(&mut self) -> wasmtime::Result<()> {
        if self.ask_video(VideoAsk::Stop) {
            self.video.playing = false;
        }
        Ok(())
    }

    fn pause(&mut self) -> wasmtime::Result<()> {
        if self.ask_video(VideoAsk::Pause) {
            self.video.clock.paused = true;
        }
        Ok(())
    }

    fn resume(&mut self) -> wasmtime::Result<()> {
        if self.ask_video(VideoAsk::Resume) {
            self.video.clock.paused = false;
        }
        Ok(())
    }

    fn paused(&mut self) -> wasmtime::Result<bool> {
        Ok(self.video.playing && self.video.clock.paused)
    }

    fn position(&mut self) -> wasmtime::Result<u32> {
        Ok(self.video.clock.position_ms)
    }

    fn duration(&mut self) -> wasmtime::Result<u32> {
        Ok(self.video.clock.duration_ms)
    }

    fn speed(&mut self, percent: u32) -> wasmtime::Result<()> {
        self.ask_video(VideoAsk::Speed(percent.clamp(SPEEDS.0, SPEEDS.1)));
        Ok(())
    }

    fn seek(&mut self, ms: u32) -> wasmtime::Result<()> {
        if self.ask_video(VideoAsk::Seek(ms)) {
            self.video.clock.position_ms = ms;
        }
        Ok(())
    }

    fn mute(&mut self, on: bool) -> wasmtime::Result<()> {
        self.ask_video(VideoAsk::Mute(on));
        Ok(())
    }

    fn make(&mut self, path: String, to: String, how: video::Making) -> wasmtime::Result<u32> {
        Ok(self.make_film(&path, &to, how))
    }

    fn made(&mut self, id: u32) -> wasmtime::Result<Option<video::Progress>> {
        Ok(self.film_made(id))
    }

    fn stop_making(&mut self, id: u32) -> wasmtime::Result<()> {
        self.stop_film_made(id);
        Ok(())
    }

    fn frames(&mut self, path: String, moments: Vec<u32>, side: u32) -> wasmtime::Result<Vec<u32>> {
        Ok(self.film_frames(&path, &moments, side))
    }
}

impl AppState {
    /// Whether `path` is a file of the shared files the app may read.
    fn is_shared_file(&self, path: &str) -> bool {
        self.shared_at(path).is_some_and(|file| file.is_file())
    }

    /// What is known of the video at `path`, once it was looked at.
    fn film(&mut self, path: &str) -> Option<&Known> {
        let (file, bell) = (self.shared_at(path)?, self.fetches.bell());
        self.shared.films.about(&file, &bell)
    }

    /// What plays, for an app that may hear of it: one that needs no files
    /// hears only of its own.
    fn heard(&self) -> Option<&AudioView> {
        let playing = self.audio.playing.as_deref();
        let own = || self.sounded && playing.is_none_or(|path| own_path(path).is_some());
        (self.may("files") || own()).then_some(&self.audio)
    }

    /// Whether it asked for a sound of its own that does not play yet.
    fn begins(&self) -> bool {
        self.sounded && self.requests.audio.iter().any(|ask| matches!(ask, AudioAsk::Play(_)))
    }

    /// Next or Previous asked for on the headphones, for the app to take.
    pub(crate) fn skip(&mut self, skip: Skip) {
        if self.heard().is_some() && self.skips.len() < MAX_ASKS {
            self.skips.push_back(skip);
        }
    }

    /// What is asked of the video that plays; whether one does.
    fn ask_video(&mut self, ask: VideoAsk) -> bool {
        let asks = self.video.playing && self.requests.video.len() < MAX_ASKS;
        if asks {
            self.requests.video.push(ask);
        }
        asks
    }

    /// `frame` of its video put in the view's place, of which it is told if
    /// it is the video's first; whether it plays one.
    pub(crate) fn show_video(&mut self, frame: Bitmap) -> bool {
        let Some(view) = self.video.view else {
            return false;
        };
        if !std::mem::replace(&mut self.video.seen, true) {
            self.frame_after(Duration::ZERO);
        }
        self.images.replace(view, frame)
    }

    fn ask_audio(&mut self, ask: AudioAsk) {
        let own = matches!(&ask, AudioAsk::Play(path) if own_path(path).is_some());
        let may = own || self.begins() || self.heard().is_some();
        if may && self.requests.audio.len() < MAX_ASKS {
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
    fn a_video_is_paused_and_moved_only_while_one_plays() {
        let mut state = state(&["files"]);
        video::Host::pause(&mut state).unwrap();
        video::Host::seek(&mut state, 4_000).unwrap();
        video::Host::speed(&mut state, 150).unwrap();
        assert_eq!(state.requests.video, [], "none plays");
        state.video.playing = true;
        video::Host::pause(&mut state).unwrap();
        video::Host::seek(&mut state, 4_000).unwrap();
        assert_eq!(state.requests.video, [VideoAsk::Pause, VideoAsk::Seek(4_000)]);
        state.requests.video.clear();
        video::Host::speed(&mut state, 150).unwrap();
        video::Host::speed(&mut state, 900).unwrap();
        assert_eq!(state.requests.video, [VideoAsk::Speed(150), VideoAsk::Speed(200)]);
        assert!(video::Host::paused(&mut state).unwrap());
        assert_eq!(video::Host::position(&mut state).unwrap(), 4_000, "at once");
    }

    #[test]
    fn a_video_is_said_to_be_seen_from_its_first_frame_on() {
        let mut state = state(&["storage"]);
        let frame = || Bitmap::from_rgba(1, 1, vec![9; 4]).unwrap();
        assert!(!state.show_video(frame()), "none plays");
        let play = |state: &mut AppState| {
            state.video.view = Some(state.images.insert(frame()));
            state.video.seen = false;
        };
        play(&mut state);
        assert!(!video::Host::seen(&mut state).unwrap());
        assert!(state.show_video(frame()) && video::Host::seen(&mut state).unwrap());
        assert!(state.requests.frame_at.take().is_some(), "its app looks at once");
        state.show_video(frame());
        assert!(state.requests.frame_at.is_none(), "and not for the others");
    }

    #[test]
    fn the_volume_changes_only_as_the_person_does_something() {
        let mut state = state(&["files"]);
        state.audio.volume = 20;
        state.set_volume(90).unwrap();
        assert_eq!((state.volume().unwrap(), state.requests.audio.len()), (20, 0));
        state.answering = true;
        state.set_volume(130).unwrap();
        assert_eq!(state.requests.audio, [AudioAsk::Volume(100)]);
    }

    #[test]
    fn an_app_that_needs_no_files_has_to_do_with_its_own_sound_alone() {
        let data = std::env::temp_dir().join(format!("bek-sounded-{}", std::process::id()));
        let mut state = state(&["storage"]);
        state.shared.private = crate::private::Private::new(&data);
        std::fs::create_dir_all(data.join("files")).unwrap();
        std::fs::write(data.join("files/a.ogg"), b"OggS").unwrap();
        state.audio.playing = Some("Music/song.mp3".to_owned());
        state.pause().unwrap();
        assert!(!state.play("Music/song.mp3".to_owned()).unwrap());
        assert_eq!((state.playing().unwrap(), state.requests.audio.len()), (None, 0));
        assert!(state.play("~/a.ogg".to_owned()).unwrap());
        state.speed(900).unwrap();
        let asked = [AudioAsk::Play("~/a.ogg".to_owned()), AudioAsk::Speed(200)];
        assert_eq!(std::mem::take(&mut state.requests.audio), asked);
        state.stop().unwrap();
        assert_eq!(state.requests.audio, [], "the song is another's");
        state.audio.playing = Some("~/a.ogg".to_owned());
        state.stop().unwrap();
        assert_eq!(state.requests.audio, [AudioAsk::Stop]);
        assert_eq!(state.playing().unwrap().as_deref(), Some("~/a.ogg"));
        std::fs::remove_dir_all(data).unwrap();
    }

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
