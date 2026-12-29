//! The phone's sound and its video, stood in for: a song an app plays is
//! said to play, paused, moved and stopped as it asks, and its volume kept,
//! but nothing is heard; a voice message (Ogg Opus) is said to be as long as
//! it is. A video shows its first frame, when the preview can open it
//! (`films`), and is as far into it as the app moves it. Time does not go on
//! in either, so a screen is the same each time.

use std::path::Path;

use apphost::{App, AudioAsk, AudioView, Film, VideoAsk, VideoClock};
use sound::OpusReader;

use crate::films;

/// How loud the phone is at first, in percent.
const VOLUME: u8 = 60;
/// The room of the phone's disk, in bytes: all of it, and what is free.
const ROOM: (u64, u64) = (64 << 30, 46 << 30);

/// What plays, as the preview says it.
pub struct Media {
    audio: AudioView,
    video: VideoClock,
}

impl Default for Media {
    fn default() -> Self {
        let audio = AudioView { volume: VOLUME, ..AudioView::default() };
        Self { audio, video: VideoClock::default() }
    }
}

impl Media {
    /// What the app hears of before its first update.
    pub fn begin(&self, app: &mut App) {
        app.set_audio(self.audio.clone());
        app.set_room(ROOM.0, ROOM.1);
    }

    /// What `app` asked of its sound and its video done, a line for each;
    /// it then sees so at its next update, now.
    pub fn answer(&mut self, app: &mut App) -> Vec<String> {
        let (sound, moves) = (app.take_audio_asks(), app.take_video_asks());
        if sound.is_empty() && moves.is_empty() {
            return Vec::new();
        }
        let mut said: Vec<String> = sound.iter().map(|ask| format!("audio: {ask:?}")).collect();
        said.extend(moves.iter().map(|ask| format!("video: {ask:?}")));
        for ask in sound {
            self.hear(app, ask);
        }
        for ask in moves {
            self.show(app, ask);
        }
        app.set_audio(self.audio.clone());
        app.set_video_clock(self.video);
        app.refresh();
        said
    }

    fn hear(&mut self, app: &App, ask: AudioAsk) {
        if let AudioAsk::Play(path) = &ask {
            let duration_ms = app.file_at(path).map_or(0, |file| voice_length(&file));
            self.audio.duration_ms = duration_ms;
        }
        self.turn(ask);
    }

    fn turn(&mut self, ask: AudioAsk) {
        let (volume, duration_ms) = (self.audio.volume, self.audio.duration_ms);
        match ask {
            AudioAsk::Play(path) => {
                let playing = Some(path);
                self.audio = AudioView { playing, volume, duration_ms, ..AudioView::default() };
            }
            AudioAsk::Stop => self.audio = AudioView { volume, ..AudioView::default() },
            AudioAsk::Pause => self.audio.paused = true,
            AudioAsk::Resume => self.audio.paused = false,
            AudioAsk::Seek(ms) => self.audio.position_ms = ms,
            AudioAsk::Volume(percent) => self.audio.volume = percent,
            // Said in the log: no time goes on for it to be quicker.
            AudioAsk::Speed(_) => {}
        }
    }

    fn show(&mut self, app: &mut App, ask: VideoAsk) {
        match ask {
            VideoAsk::Play(path) => {
                let film = app.file_at(&path).and_then(|file| films::film(&file));
                let duration_ms = film.as_ref().map_or(0, |film| film.length_ms);
                self.video = VideoClock { duration_ms, ..VideoClock::default() };
                if let Some(Film { width, height, rgba, .. }) = film {
                    app.put_video_frame(width, height, rgba);
                }
            }
            VideoAsk::Stop => self.video = VideoClock::default(),
            VideoAsk::Pause => self.video.paused = true,
            VideoAsk::Resume => self.video.paused = false,
            // Nothing is heard here at all.
            VideoAsk::Mute(_) => {}
            VideoAsk::Seek(ms) => self.video.position_ms = ms.min(self.video.duration_ms),
            // Said in the log: no time goes on for it to be quicker.
            VideoAsk::Speed(_) => {}
        }
    }
}

/// How long the voice message in `file` is, in ms; 0 for another song.
fn voice_length(file: &Path) -> u32 {
    let voice = OpusReader::open(file).ok().flatten();
    let frames = voice.map_or(0, |voice| voice.frames());
    u32::try_from(frames * 1000 / u64::from(sound::RATE)).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_song_plays_as_it_is_asked_as_loud_as_before() {
        let mut media = Media::default();
        media.turn(AudioAsk::Volume(35));
        media.turn(AudioAsk::Play("Music/a.mp3".to_owned()));
        media.turn(AudioAsk::Seek(4_000));
        media.turn(AudioAsk::Pause);
        assert_eq!(media.audio.playing.as_deref(), Some("Music/a.mp3"));
        assert_eq!((media.audio.position_ms, media.audio.volume), (4_000, 35));
        assert!(media.audio.paused);
        media.turn(AudioAsk::Stop);
        assert_eq!((media.audio.playing, media.audio.volume), (None, 35));
    }
}
