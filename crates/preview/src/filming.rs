//! The videos an app makes to send, as the preview has them: what its camera
//! sees (the picture that stands in for it, `--camera`) and the microphone's
//! hum recorded, a video cut or made smaller, and small pictures of one, all
//! by the computer's `ffmpeg`, at once. Where there is none, a film comes to
//! nothing, as on a phone that cannot make it. A test's clock stands still,
//! and a film then is [`HELD`] long from its start.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use apphost::{App, FilmAsk, Filming, Made, Making};

use crate::films;
use crate::log::{Log, Source};

/// How long a film is while the clock stands still.
const HELD: Duration = Duration::from_secs(8);
/// How loud what it hears is, of 100.
const LOUDNESS: u32 = 40;
/// The hum, as `ffmpeg` makes one; and what a phone's films are coded as.
const HUM: &str = "sine=frequency=180:sample_rate=48000";
const CODED: [&str; 12] = [
    "-c:v",
    "libx264",
    "-profile:v",
    "main",
    "-pix_fmt",
    "yuv420p",
    "-c:a",
    "aac",
    "-movflags",
    "+faststart",
    "-f",
    "mp4",
];

/// A film that is recorded.
struct Going {
    file: PathBuf,
    side: u32,
    since: Instant,
}

/// What an app's films are made with.
#[derive(Default)]
pub struct Films {
    going: Option<Going>,
    /// Whether the clock stands still.
    pub still: bool,
}

impl Films {
    /// The app told how the film it records goes on.
    pub fn tell(&self, app: &mut App) {
        if let Some(going) = &self.going {
            app.set_film(Filming { ms: millis(self.length(going)), loudness: LOUDNESS });
        }
    }

    /// What `app` asked of its films done; `sees` is the picture its camera
    /// has.
    pub fn answer(&mut self, app: &mut App, sees: Option<&Path>, log: &mut Log) {
        for ask in app.take_film_asks() {
            log.push(Source::App, said(&ask));
            match ask {
                FilmAsk::Record { file, side } => {
                    self.going = Some(Going { file, side, since: Instant::now() });
                }
                FilmAsk::End { kept } => {
                    let Some(going) = self.going.take() else {
                        continue;
                    };
                    let length = self.length(&going);
                    let film = sees.filter(|_| kept).map(|sees| recorded(&going, sees, length));
                    let whole = film.is_some_and(|film| ran(film, log));
                    app.film_ended(if whole { millis(length) } else { 0 });
                }
                FilmAsk::Make(making) => {
                    let whole = ran(made(&making), log);
                    app.film_made(making.id, if whole { Made::Whole } else { Made::Failed });
                }
                FilmAsk::StopMaking(_) => {}
                FilmAsk::Frames { file, moments, side } => {
                    for (ms, picture) in moments {
                        if let Some((size, rgba)) = films::shown_at(&file, ms, side) {
                            app.put_film_picture(picture, size, rgba);
                        }
                    }
                }
            }
        }
    }

    fn length(&self, going: &Going) -> Duration {
        if self.still { HELD } else { going.since.elapsed() }
    }
}

/// `sees`, `length` long, the middle of it a square, with the hum.
fn recorded(going: &Going, sees: &Path, length: Duration) -> Command {
    let (side, seconds) = (going.side, format!("{:.3}", length.as_secs_f64()));
    let cut = format!("crop='min(iw,ih)':'min(iw,ih)',scale={side}:{side}");
    let mut film = quiet();
    film.args(["-loop", "1", "-framerate", "30", "-i"]).arg(films::named(sees));
    film.args(["-f", "lavfi", "-i", HUM, "-t", &seconds, "-vf", &cut, "-b:v", "1M"]);
    film.args(["-ac", "1", "-b:a", "64k"]).args(CODED).arg(films::named(&going.file));
    film
}

/// What `making` asks for.
fn made(making: &Making) -> Command {
    let seconds = |ms: u32| format!("{:.3}", f64::from(ms) / 1000.0);
    let mut film = quiet();
    film.args(["-ss", &seconds(making.start_ms)]);
    if let Some(end) = making.end_ms {
        film.args(["-to", &seconds(end)]);
    }
    film.arg("-i").arg(films::named(&making.from));
    let side = making.side.unwrap_or(u32::MAX).to_string();
    let fitted = format!(
        "scale='if(lt(iw,ih),2*trunc(min(iw,{side})/2),-2)':'if(lt(iw,ih),-2,2*trunc(min(ih,{side})/2))'"
    );
    film.args(["-vf", &fitted, "-b:v", &making.bitrate.to_string()]);
    film.args(if making.muted { &["-an"][..] } else { &["-ac", "2", "-b:a", "128k"] });
    film.args(CODED).arg(films::named(&making.to));
    film
}

fn quiet() -> Command {
    let mut command = Command::new("ffmpeg");
    command.args(["-v", "error", "-n"]).stdin(Stdio::null());
    command
}

/// Whether `film` was made; why not is logged.
fn ran(mut film: Command, log: &mut Log) -> bool {
    let why = match film.output() {
        Ok(out) if out.status.success() => return true,
        Ok(out) => String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        Err(error) => format!("a film is made here by ffmpeg: {error}"),
    };
    log.push(Source::Preview, why);
    false
}

fn millis(length: Duration) -> u32 {
    u32::try_from(length.as_millis()).unwrap_or(u32::MAX)
}

fn said(ask: &FilmAsk) -> String {
    let name = |file: &Path| file.file_name().unwrap_or_default().to_string_lossy().into_owned();
    match ask {
        FilmAsk::Record { file, side } => format!("film: records {} at {side}", name(file)),
        FilmAsk::End { kept: true } => "film: ended".to_owned(),
        FilmAsk::End { kept: false } => "film: dropped".to_owned(),
        FilmAsk::Make(making) => {
            format!("film: {} made of {}", name(&making.to), name(&making.from))
        }
        FilmAsk::StopMaking(_) => "film: not made after all".to_owned(),
        FilmAsk::Frames { file, moments, .. } => {
            format!("film: {} pictures of {}", moments.len(), name(file))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_film_is_recorded_and_another_made_of_it_smaller_shorter_and_silent() {
        let folder = std::env::temp_dir().join(format!("bek-filming-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (picture, round) = (folder.join("picture.png"), folder.join("round.mp4"));
        image::RgbaImage::from_pixel(120, 160, image::Rgba([90, 20, 20, 255]))
            .save(&picture)
            .unwrap();
        let mut log = Log::new(false);
        let going = Going { file: round.clone(), side: 96, since: Instant::now() };
        if !ran(recorded(&going, &picture, Duration::from_millis(2_000)), &mut log) {
            // The computer has no ffmpeg that makes them.
            return;
        }
        let film = films::open(&round).unwrap();
        assert_eq!((film.width, film.height), (96, 96));
        assert!((1_950..=2_100).contains(&film.length_ms), "{}", film.length_ms);
        let to = folder.join("sent.mp4");
        let making = Making {
            id: 1,
            from: round,
            to: to.clone(),
            start_ms: 500,
            end_ms: Some(1_500),
            side: Some(64),
            muted: true,
            bitrate: 200_000,
        };
        assert!(ran(made(&making), &mut log));
        let film = films::open(&to).unwrap();
        assert_eq!((film.width, film.height), (64, 64));
        assert!((950..=1_100).contains(&film.length_ms), "{}", film.length_ms);
        assert_eq!(films::shown_at(&to, 500, 32).unwrap().0, (32, 32));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
