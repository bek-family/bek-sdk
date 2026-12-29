//! Videos an app makes to send: what its camera sees recorded into a file of
//! its own (`camera`'s films), a video cut, made smaller or silent (`video`'s
//! `make`), and small pictures of a video at given moments, for the strip it
//! is cut by (`frames`). The app asks; the embedder, if it offers this
//! ([`App::offer_films`](crate::App::offer_films)), records and codes, and
//! says how each goes on.

use std::fs;
use std::path::PathBuf;

use render::Bitmap;

use crate::bindings::bek::phone::{camera, video};
use crate::private::own_path;
use crate::state::AppState;

/// A film as it is recorded: how long it is, in ms, and how loud what is
/// heard now is, of 100.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Filming {
    pub ms: u32,
    pub loudness: u32,
}

/// A video asked to be made of another: its number, the files, the part of
/// it that is kept, in ms, how long its shorter side is, as it is for none,
/// whether it is without its sound, and the bits a second of its pictures.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Making {
    pub id: u32,
    pub from: PathBuf,
    pub to: PathBuf,
    pub start_ms: u32,
    pub end_ms: Option<u32>,
    pub side: Option<u32>,
    pub muted: bool,
    pub bitrate: u32,
}

/// How far a video being made is: so many thousandths, whole, or not made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Made {
    Going(u32),
    Whole,
    Failed,
}

/// What an app asked of its films.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilmAsk {
    /// What its camera's view shows recorded into the file here, a square of
    /// `side` pixels, with what the microphone hears.
    Record { file: PathBuf, side: u32 },
    /// The recording ended: kept, or not.
    End { kept: bool },
    /// A video made of another, once those asked for before it are.
    Make(Making),
    /// The one of that number stopped.
    StopMaking(u32),
    /// What the video in `file` shows at each of the moments, in ms, no side
    /// over `side`, for the app's picture of the number beside it
    /// ([`App::put_film_picture`](crate::App::put_film_picture)).
    Frames { file: PathBuf, moments: Vec<(u32, u32)>, side: u32 },
}

/// An app's films: whether the device makes any, the one it records, the
/// length of the one that ended until it hears of it, and those it has made
/// of others, by their numbers.
#[derive(Debug, Default)]
pub struct Films {
    pub offered: bool,
    pub going: Option<Filming>,
    pub ended: Option<u32>,
    pub making: Vec<(u32, Made)>,
    last: u32,
}

/// The smallest and the largest film a camera records, in pixels a side; the
/// shortest side a video is made with, and the fewest and the most bits a
/// second.
const SIDES: (u32, u32) = (64, 1080);
const SHORTEST: u32 = 64;
const BITRATES: (u32, u32) = (50_000, 20_000_000);
/// The most asks an app may leave untaken, and videos it may have made at
/// once; the most pictures of a video it asks for at once, and the longest
/// side of one.
const MAX_ASKS: usize = 16;
const MAX_MAKING: usize = 32;
const MAX_FRAMES: usize = 32;
const FRAME_SIDE: u32 = 512;

impl AppState {
    pub(crate) fn begin_film(&mut self, path: &str, side: u32) -> bool {
        let records = self.films.offered && self.recorder.offered && self.may("microphone");
        let free = !self.camera.recording && self.films.going.is_none();
        let sees = self.may("camera") && self.camera.view.is_some();
        let fits = side.is_multiple_of(2) && (SIDES.0..=SIDES.1).contains(&side);
        if !(records && free && sees && fits) || own_path(path).is_none() {
            return false;
        }
        let Some(file) = self.new_film(path) else {
            return false;
        };
        let asked = self.ask_films(FilmAsk::Record { file, side });
        if asked {
            (self.films.going, self.films.ended) = (Some(Filming::default()), None);
        }
        asked
    }

    pub(crate) fn film_now(&self) -> Option<camera::Filming> {
        self.films.going.map(|Filming { ms, loudness }| camera::Filming { ms, loudness })
    }

    pub(crate) fn end_film(&mut self, kept: bool) {
        if self.films.going.is_some() {
            self.ask_films(FilmAsk::End { kept });
        }
    }

    pub(crate) fn make_film(&mut self, path: &str, to: &str, how: video::Making) -> u32 {
        let from = self.shared_at(path).filter(|file| file.is_file());
        let cut = how.end.is_none_or(|end| end > how.start);
        if !self.films.offered || !cut || self.films.making.len() >= MAX_MAKING {
            return 0;
        }
        let Some((from, to)) = from.and_then(|from| Some((from, self.new_film(to)?))) else {
            return 0;
        };
        let video::Making { start, end, side, muted, bitrate } = how;
        let id = self.films.last.wrapping_add(1).max(1);
        let making = Making {
            id,
            from,
            to,
            start_ms: start,
            end_ms: end,
            side: side.map(|side| side.max(SHORTEST)),
            muted,
            bitrate: bitrate.clamp(BITRATES.0, BITRATES.1),
        };
        if !self.ask_films(FilmAsk::Make(making)) {
            return 0;
        }
        self.films.last = id;
        self.films.making.push((id, Made::Going(0)));
        id
    }

    /// How far the video of that number is; once it is made, or is not, it
    /// is said and forgotten.
    pub(crate) fn film_made(&mut self, id: u32) -> Option<video::Progress> {
        let at = self.films.making.iter().position(|(its, _)| *its == id)?;
        let (_, made) = self.films.making[at];
        if let Made::Going(part) = made {
            return Some(video::Progress::Going(part));
        }
        self.films.making.remove(at);
        Some(if made == Made::Whole { video::Progress::Made } else { video::Progress::Failed })
    }

    pub(crate) fn stop_film_made(&mut self, id: u32) {
        if self.films.making.iter().any(|(its, made)| *its == id && matches!(made, Made::Going(_)))
        {
            self.ask_films(FilmAsk::StopMaking(id));
        }
    }

    /// Clear pictures for what the video at `path` shows at each of
    /// `moments`, and the device asked to read them.
    pub(crate) fn film_frames(&mut self, path: &str, moments: &[u32], side: u32) -> Vec<u32> {
        let file = self.shared_at(path).filter(|file| file.is_file());
        let Some(file) = file.filter(|_| self.films.offered && !moments.is_empty()) else {
            return Vec::new();
        };
        let mut pictures = Vec::new();
        for _ in moments.iter().take(MAX_FRAMES) {
            let clear = Bitmap::from_rgba(1, 1, vec![0; 4]);
            pictures.extend(clear.and_then(|clear| self.shown(clear, 0)));
        }
        let moments = moments.iter().copied().zip(pictures.iter().copied()).collect();
        let side = side.clamp(1, FRAME_SIDE);
        self.ask_films(FilmAsk::Frames { file, moments, side });
        pictures
    }

    /// Where a new film goes, at `path`, the folders it is in made; none
    /// when something is there, or it is no place of the app's.
    fn new_film(&mut self, path: &str) -> Option<PathBuf> {
        let file = self.place_for(path, 0).filter(|file| file.symlink_metadata().is_err())?;
        let made = file.parent().is_some_and(|folder| fs::create_dir_all(folder).is_ok());
        made.then_some(file)
    }

    fn ask_films(&mut self, ask: FilmAsk) -> bool {
        let takes = self.requests.films.len() < MAX_ASKS;
        if takes {
            self.requests.films.push(ask);
        }
        takes
    }
}

#[cfg(test)]
mod tests {
    use super::camera::Host as _;
    use super::video::Host as _;
    use super::*;
    use crate::calls::tests::state;
    use crate::private::Private;
    use crate::{Cameras, FilmAsk};

    /// An app that `needs` that, on a device that makes films, with a video
    /// of its own at `~/a.mp4`.
    fn app(name: &str, needs: &[&str]) -> (AppState, PathBuf) {
        let folder = std::env::temp_dir().join(format!("bek-films-{name}-{}", std::process::id()));
        _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let mut app = state(needs);
        app.shared.private = Private::new(&folder);
        app.camera.cameras = Cameras { back: true, front: true, ..Cameras::default() };
        (app.films.offered, app.recorder.offered) = (true, true);
        let video = app.place_for("~/a.mp4", 0).unwrap();
        fs::write(video, b"a video").unwrap();
        (app, folder)
    }

    const HOW: video::Making =
        video::Making { start: 0, end: None, side: Some(480), muted: false, bitrate: 1_200_000 };

    #[test]
    fn what_the_camera_sees_is_recorded_only_with_a_view_and_a_microphone_it_may_use() {
        let (mut app, folder) = app("record", &["storage", "camera", "microphone"]);
        let begun =
            |app: &mut AppState, path: &str, side| app.start_film(path.to_owned(), side).unwrap();
        assert!(!begun(&mut app, "~/round/a.mp4", 384), "there is no view yet");
        camera::Host::view(&mut app).unwrap();
        assert!(!begun(&mut app, "Movies/a.mp4", 384), "a place that is not its own");
        assert!(!begun(&mut app, "~/a.mp4", 384), "over a file");
        assert!(!begun(&mut app, "~/b.mp4", 383) && !begun(&mut app, "~/b.mp4", 4_000));
        app.needs.retain(|need| need != "microphone");
        assert!(!begun(&mut app, "~/round/a.mp4", 384));
        app.needs.push("microphone".to_owned());
        assert!(begun(&mut app, "~/round/a.mp4", 384));
        assert!(app.film().unwrap().is_some() && !begun(&mut app, "~/b.mp4", 384), "one at a time");
        app.start_video().unwrap();
        assert!(!app.camera.recording, "nor a video meanwhile");
        app.stop_film().unwrap();
        let asks = std::mem::take(&mut app.requests.films);
        assert!(matches!(&asks[0], FilmAsk::Record { file, side: 384 } if file.ends_with("a.mp4")));
        assert_eq!(asks[1..], [FilmAsk::End { kept: true }]);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_video_is_made_of_another_and_what_came_of_it_is_said_once() {
        let (mut app, folder) = app("make", &["storage"]);
        let make = |app: &mut AppState, path: &str, to: &str, how| {
            app.make(path.to_owned(), to.to_owned(), how).unwrap()
        };
        assert_eq!(make(&mut app, "~/none.mp4", "~/b.mp4", HOW), 0);
        assert_eq!(make(&mut app, "~/a.mp4", "~/a.mp4", HOW), 0, "never over one");
        let nothing = video::Making { start: 900, end: Some(900), ..HOW };
        assert_eq!(make(&mut app, "~/a.mp4", "~/b.mp4", nothing), 0);
        let first = make(&mut app, "~/a.mp4", "~/sent/b.mp4", HOW);
        let second = make(&mut app, "~/a.mp4", "~/c.mp4", HOW);
        assert!(first != 0 && second != first);
        assert!(matches!(app.made(first).unwrap(), Some(video::Progress::Going(0))));
        app.films.making[0].1 = Made::Whole;
        assert!(matches!(app.made(first).unwrap(), Some(video::Progress::Made)));
        assert!(app.made(first).unwrap().is_none());
        app.stop_making(first).unwrap();
        app.stop_making(second).unwrap();
        assert_eq!(app.requests.films[2..], [FilmAsk::StopMaking(second)]);
        app.films.offered = false;
        assert_eq!(make(&mut app, "~/a.mp4", "~/d.mp4", HOW), 0, "the device makes none");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_frames_of_a_video_are_clear_until_the_device_has_read_them() {
        let (mut app, folder) = app("frames", &["storage"]);
        assert_eq!(app.frames("~/none.mp4".to_owned(), vec![0], 44).unwrap(), [] as [u32; 0]);
        let pictures = app.frames("~/a.mp4".to_owned(), vec![100, 300], 44).unwrap();
        assert_eq!(pictures.len(), 2);
        assert_eq!(app.images.size(pictures[1]), Some((1.0, 1.0)));
        let Some(FilmAsk::Frames { moments, side: 44, .. }) = app.requests.films.first() else {
            panic!("{:?}", app.requests.films);
        };
        assert_eq!(*moments, [(100, pictures[0]), (300, pictures[1])]);
        fs::remove_dir_all(folder).unwrap();
    }
}
