//! The phone's sound and its video, stood in for: a song an app plays is
//! said to play, paused, moved and stopped as it asks, and its volume kept,
//! but nothing is heard; a voice message (Ogg Opus) is said to be as long as
//! it is. A video shows its first frame, when it is one the phone's camera
//! recorded, and is as far into it as the app moves it. Time does not go on
//! in either, so a screen is the same each time.

use std::fs;
use std::path::Path;

use apphost::{App, AudioAsk, AudioView, VideoAsk, VideoClock};
use sound::OpusReader;

/// How loud the phone is at first, in percent.
const VOLUME: u8 = 60;
/// The room of the phone's disk, in bytes: all of it, and what is free.
const ROOM: (u64, u64) = (64 << 30, 46 << 30);
/// The most of a video read for its length and its first frame.
const HEAD: usize = 4 << 20;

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
                let bytes = app.file_at(&path).and_then(|file| fs::read(file).ok());
                let head = bytes.as_deref().map_or(&[][..], |all| &all[..all.len().min(HEAD)]);
                self.video = VideoClock {
                    duration_ms: avi_length(head).unwrap_or(0),
                    ..VideoClock::default()
                };
                let frame = first_frame(head).and_then(|jpeg| image::load_from_memory(jpeg).ok());
                if let Some(frame) = frame {
                    let rgba = frame.into_rgba8();
                    app.put_video_frame(rgba.width(), rgba.height(), rgba.into_raw());
                }
            }
            VideoAsk::Stop => self.video = VideoClock::default(),
            VideoAsk::Pause => self.video.paused = true,
            VideoAsk::Resume => self.video.paused = false,
            VideoAsk::Seek(ms) => self.video.position_ms = ms.min(self.video.duration_ms),
        }
    }
}

/// How long the voice message in `file` is, in ms; 0 for another song.
fn voice_length(file: &Path) -> u32 {
    let voice = OpusReader::open(file).ok().flatten();
    let frames = voice.map_or(0, |voice| voice.frames());
    u32::try_from(frames * 1000 / u64::from(sound::RATE)).unwrap_or(u32::MAX)
}

/// How long an AVI is, in ms, from its main header: how long a frame
/// lasts, and how many there are.
fn avi_length(head: &[u8]) -> Option<u32> {
    let at = find(head, *b"avih")?;
    let word =
        |at: usize| head.get(at..at + 4)?.try_into().ok().map(u32::from_le_bytes).map(u64::from);
    u32::try_from(word(at + 8)? * word(at + 24)? / 1000).ok()
}

/// The JPEG of an AVI's first frame.
fn first_frame(head: &[u8]) -> Option<&[u8]> {
    let at =
        find(head, *b"movi").and_then(|movie| Some(movie + find(&head[movie..], *b"00dc")?))?;
    let size = u32::from_le_bytes(head.get(at + 4..at + 8)?.try_into().ok()?) as usize;
    head.get(at + 8..at + 8 + size)
}

fn find(bytes: &[u8], word: [u8; 4]) -> Option<usize> {
    bytes.windows(4).position(|four| four == word)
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

    #[test]
    fn an_avi_says_its_length_and_has_its_first_frame() {
        let mut head = b"RIFF....AVI avih8...".to_vec();
        head.extend(40_000_u32.to_le_bytes());
        head.extend([0; 12]);
        head.extend(50_u32.to_le_bytes());
        head.extend(b"LIST....movi00dc\x03\0\0\0abc");
        assert_eq!(avi_length(&head), Some(2_000));
        assert_eq!(first_frame(&head), Some(&b"abc"[..]));
        assert_eq!((avi_length(b"no"), first_frame(b"no")), (None, None));
    }
}
