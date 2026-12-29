//! The phone's microphone as the preview has it: it hears a low hum, and
//! records that into the file the app asked for, WAV or Ogg Opus as it is
//! named. A test's clock stands still, and so does a recording then: it is
//! [`HELD`] long from its start.

use std::f32::consts::TAU;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use apphost::{App, RecorderAsk, Recording};
use sound::OpusWriter;

use crate::filming::Films;
use crate::log::{Log, Source};

/// How long a recording is while the clock stands still.
const HELD: Duration = Duration::from_secs(8);
/// A WAV file's samples a second, the hum's pitch, and how loud it is of
/// the most.
const RATE: u32 = 16_000;
const PITCH: f32 = 180.0;
const LOUD: f32 = 0.2;
/// How long the hum swells and sinks.
const SWELL_MS: u32 = 900;

/// A recording that goes on.
struct Going {
    file: PathBuf,
    /// What was recorded before it was last held.
    before: Duration,
    /// Since when it goes on; none while it is held.
    since: Option<Instant>,
}

/// The microphone, and what it records; and the films (`filming`).
#[derive(Default)]
pub struct Recorder {
    going: Option<Going>,
    /// Whether the clock stands still.
    still: bool,
    films: Films,
}

impl Recorder {
    /// The clock stands still, or goes.
    pub fn hold_still(&mut self, still: bool) {
        (self.still, self.films.still) = (still, still);
    }

    /// The app told how its recording goes on.
    pub fn tell(&self, app: &mut App) {
        self.films.tell(app);
        if let Some(going) = &self.going {
            let ms = millis(self.length(going));
            let loudness = 40 + (ms % SWELL_MS) * 50 / SWELL_MS;
            app.set_recording(Recording { ms, paused: going.since.is_none(), loudness });
        }
    }

    /// What `app` asked of the microphone done, and of its films; `camera` is
    /// the picture its camera sees.
    pub fn answer(&mut self, app: &mut App, camera: Option<&Path>, log: &mut Log) {
        self.films.answer(app, camera, log);
        for ask in app.take_recorder_asks() {
            log.push(Source::App, said(&ask));
            match ask {
                RecorderAsk::Start(file) => {
                    let (before, since) = (Duration::ZERO, Some(Instant::now()));
                    self.going = Some(Going { file, before, since });
                }
                RecorderAsk::Pause => self.hold(),
                RecorderAsk::Resume => {
                    if let Some(going) = &mut self.going {
                        going.since = Some(Instant::now());
                    }
                }
                RecorderAsk::Stop => self.end(app, log),
            }
        }
    }

    fn hold(&mut self) {
        if let Some(going) = &mut self.going {
            going.before += going.since.take().map_or(Duration::ZERO, |since| since.elapsed());
        }
    }

    fn end(&mut self, app: &mut App, log: &mut Log) {
        let Some(going) = self.going.take() else {
            return;
        };
        let ms = millis(self.length(&going));
        let voice = going.file.extension().is_some_and(|kind| kind == "ogg");
        let bytes = if voice { voiced(ms) } else { Ok(hum(ms)) };
        let kept = bytes.and_then(|bytes| fs::write(&going.file, bytes));
        if let Err(error) = &kept {
            log.push(Source::Preview, format!("{}: {error}", going.file.display()));
        }
        app.recording_ended(if kept.is_ok() { ms } else { 0 });
    }

    fn length(&self, going: &Going) -> Duration {
        let on = going.since.map_or(Duration::ZERO, |since| since.elapsed());
        if self.still { HELD } else { going.before + on }
    }
}

fn millis(length: Duration) -> u32 {
    u32::try_from(length.as_millis()).unwrap_or(u32::MAX)
}

fn said(ask: &RecorderAsk) -> String {
    let named = |file: &Path| file.file_name().map(|name| name.to_string_lossy().into_owned());
    match ask {
        RecorderAsk::Start(file) => {
            format!("microphone: records {}", named(file).unwrap_or_default())
        }
        RecorderAsk::Pause => "microphone: held".to_owned(),
        RecorderAsk::Resume => "microphone: on again".to_owned(),
        RecorderAsk::Stop => "microphone: ended".to_owned(),
    }
}

/// The hum's samples, `ms` of it at `rate` a second.
fn samples(rate: u32, ms: u32) -> impl ExactSizeIterator<Item = i16> {
    (0..rate / 1000 * ms).map(move |at| {
        let turn = (at % rate) as f32 * PITCH / rate as f32;
        ((turn * TAU).sin() * LOUD * f32::from(i16::MAX)) as i16
    })
}

/// A WAV file of the hum, `ms` long.
fn hum(ms: u32) -> Vec<u8> {
    let sound = samples(RATE, ms);
    let mut wav = head(sound.len() as u32 * 2);
    wav.extend(sound.flat_map(i16::to_le_bytes));
    wav
}

/// A voice message of the hum, `ms` long: Ogg Opus.
fn voiced(ms: u32) -> io::Result<Vec<u8>> {
    let mut voice = OpusWriter::new(Vec::new())?;
    voice.push(&samples(sound::RATE, ms).collect::<Vec<i16>>())?;
    voice.finish()
}

/// The head of a WAV file of `bytes` of sound: one channel, 16 bits.
fn head(bytes: u32) -> Vec<u8> {
    let mut head = Vec::with_capacity(44);
    head.extend(b"RIFF");
    head.extend((36 + bytes).to_le_bytes());
    head.extend(b"WAVEfmt ");
    head.extend(16_u32.to_le_bytes());
    head.extend([1_u16, 1].iter().flat_map(|part| part.to_le_bytes()));
    head.extend([RATE, RATE * 2].iter().flat_map(|part| part.to_le_bytes()));
    head.extend([2_u16, 16].iter().flat_map(|part| part.to_le_bytes()));
    head.extend(b"data");
    head.extend(bytes.to_le_bytes());
    head
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_of_the_hum_is_a_wav_file_of_that_length() {
        let wav = hum(1000);
        assert_eq!((&wav[..4], &wav[8..16]), (b"RIFF".as_slice(), b"WAVEfmt ".as_slice()));
        assert_eq!(wav.len(), 44 + 32_000);
        assert_eq!(wav[40..44], 32_000_u32.to_le_bytes());
    }

    #[test]
    fn a_voice_message_of_it_is_as_long_and_far_smaller() {
        let file = std::env::temp_dir().join(format!("bek-voiced-{}.ogg", std::process::id()));
        fs::write(&file, voiced(1500).unwrap()).unwrap();
        let voice = sound::OpusReader::open(&file).unwrap().expect("it is Ogg Opus");
        assert_eq!(voice.frames(), 72_000);
        assert!(fs::metadata(&file).unwrap().len() < 10_000);
        fs::remove_file(file).unwrap();
    }
}
