//! A video as it is before it plays: its first frame, how large it is and
//! how long it lasts, for a gallery's tile or a message's. The camera's
//! older ones (Motion JPEG in AVI) are read here, as a picture is; any other
//! (MP4, as the camera's are now) by the embedder's decoder
//! (`Setup::films`), if it has one. It takes a moment, so it is done on a
//! thread of its own, one video after another: an app that asks has nothing
//! at first, and runs again once there is something. A photo of very many
//! pixels takes a moment too, and goes the same way.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::SystemTime;

use image::{ImageFormat, RgbaImage};

use crate::edit::smaller;
use crate::files::picture_of;
use crate::net::Bell;

/// The ends of the names of videos.
const ENDS: [&str; 5] = ["avi", "mp4", "m4v", "mov", "mkv"];
/// How much of an AVI is read for its head and its first frame.
const HEAD: u64 = 4 << 20;
/// The longest side a first frame is kept at; and how many are kept, and
/// how many videos' sizes and lengths.
const KEPT_SIDE: u32 = 1920;
const FRAMES_KEPT: usize = 4;
const KEPT: usize = 256;

/// A video's first frame, upright, its pixels RGBA, and how long the video
/// lasts, in ms; 0 when its file does not say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Film {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub length_ms: u32,
}

/// What opens a video that is no AVI of the camera's; none for what it
/// cannot.
/// Called on a thread of its own, which it may keep waiting.
pub type OpenFilm = Arc<dyn Fn(&Path) -> Option<Film> + Send + Sync>;

/// The video in `file`, as `other` opens it when it is no AVI of the
/// camera's; none for no video.
#[must_use]
pub fn open_film(file: &Path, other: Option<&OpenFilm>) -> Option<Film> {
    recorded(file).or_else(|| other.and_then(|open| open(file)))
}

/// Whether the file at `path` is a video by its name.
pub fn is_film(path: &Path) -> bool {
    let end = path.extension().and_then(|end| end.to_str()).unwrap_or_default();
    ENDS.iter().any(|known| end.eq_ignore_ascii_case(known))
}

/// A video's first frame, as `open_film` gives it, fitted within `max`
/// pixels a side.
pub fn first_frame(file: &Path, other: Option<&OpenFilm>, max: u32) -> Option<RgbaImage> {
    let Film { width, height, rgba, .. } = open_film(file, other)?;
    RgbaImage::from_raw(width, height, rgba).map(|image| fitted(&image, max))
}

fn fitted(image: &RgbaImage, max: u32) -> RgbaImage {
    if image.width().max(image.height()) <= max { image.clone() } else { smaller(image, max) }
}

/// A file as it was when it was looked at: another has other bytes, or came
/// at another moment.
type Seen = (PathBuf, u64, Option<SystemTime>);

/// What is known of a video, its first frame while it is kept.
pub struct Known {
    pub size: (u32, u32),
    pub length_ms: u32,
    first: Option<RgbaImage>,
}

/// The way to the thread that opens videos, and back.
struct Opening {
    asked: Sender<Seen>,
    opened: Receiver<(Seen, Option<Known>)>,
}

/// The videos an app looked at.
#[derive(Default)]
pub struct Films {
    pub open: Option<OpenFilm>,
    opening: Option<Opening>,
    waits: Vec<Seen>,
    /// The newest last; none for one that could not be opened.
    known: Vec<(Seen, Option<Known>)>,
}

impl Films {
    /// The first frame of the video in `file`, or the photo there, fitted
    /// within `max` pixels a side: none until it is opened, which `bell` then
    /// says.
    pub fn picture(&mut self, file: &Path, max: u32, bell: &Bell) -> Option<RgbaImage> {
        let seen = seen(file)?;
        let known = self.known(&seen, bell)?;
        if let Some(first) = &known.first {
            return Some(fitted(first, max));
        }
        // Its frame was let go of for others'.
        self.known.retain(|(its, _)| *its != seen);
        self.ask(seen, bell);
        None
    }

    /// What is known of the video in `file`: nothing until it is opened,
    /// which `bell` then says.
    pub fn about(&mut self, file: &Path, bell: &Bell) -> Option<&Known> {
        if !is_film(file) {
            return None;
        }
        self.known(&seen(file)?, bell)
    }

    fn known(&mut self, seen: &Seen, bell: &Bell) -> Option<&Known> {
        self.take_opened();
        if let Some(at) = self.known.iter().position(|(its, _)| its == seen) {
            return self.known[at].1.as_ref();
        }
        self.ask(seen.clone(), bell);
        None
    }

    fn ask(&mut self, seen: Seen, bell: &Bell) {
        if self.waits.contains(&seen) {
            return;
        }
        if self.opening.is_none() {
            self.opening = opening(self.open.clone(), bell.clone());
        }
        let Some(opening) = &self.opening else {
            return;
        };
        bell.begin();
        if opening.asked.send(seen.clone()).is_ok() {
            self.waits.push(seen);
        } else {
            bell.ring();
        }
    }

    /// The videos opened since this was last asked made known.
    fn take_opened(&mut self) {
        let opened = self.opening.iter().flat_map(|opening| opening.opened.try_iter());
        for (seen, known) in opened {
            self.waits.retain(|its| *its != seen);
            self.known.push((seen, known));
        }
        let past = self.known.len().saturating_sub(KEPT);
        self.known.drain(..past);
        let films = self.known.iter_mut().rev().filter_map(|(_, known)| known.as_mut());
        for film in films.filter(|film| film.first.is_some()).skip(FRAMES_KEPT) {
            film.first = None;
        }
    }
}

/// The thread that opens videos begun; it ends with the app that asks.
fn opening(open: Option<OpenFilm>, bell: Bell) -> Option<Opening> {
    let (asked, asks) = mpsc::channel::<Seen>();
    let (done, opened) = mpsc::channel();
    let spawned = thread::Builder::new().name("films".to_owned()).spawn(move || {
        for seen in asks {
            let film =
                if is_film(&seen.0) { open_film(&seen.0, open.as_ref()) } else { photo(&seen.0) };
            if done.send((seen, film.and_then(kept))).is_err() {
                return;
            }
            bell.ring();
        }
    });
    spawned.ok().map(|_| Opening { asked, opened })
}

/// The photo in `file`, opened as a video of one frame.
fn photo(file: &Path) -> Option<Film> {
    let photo = picture_of(file, Some(KEPT_SIDE))?;
    let (width, height) = photo.dimensions();
    Some(Film { width, height, rgba: photo.into_raw(), length_ms: 0 })
}

/// What is kept of `film`.
fn kept(film: Film) -> Option<Known> {
    let Film { width, height, rgba, length_ms } = film;
    let image = RgbaImage::from_raw(width, height, rgba)?;
    Some(Known { size: (width, height), length_ms, first: Some(fitted(&image, KEPT_SIDE)) })
}

fn seen(file: &Path) -> Option<Seen> {
    let about = fs::metadata(file).ok().filter(fs::Metadata::is_file)?;
    Some((file.to_owned(), about.len(), about.modified().ok()))
}

/// A video the camera recorded before its videos were MP4, Motion JPEG in
/// AVI: its first frame is a JPEG after its head.
fn recorded(file: &Path) -> Option<Film> {
    let mut head = Vec::new();
    File::open(file).ok()?.take(HEAD).read_to_end(&mut head).ok()?;
    if !head.starts_with(b"RIFF") {
        return None;
    }
    let jpeg = first_jpeg(&head)?;
    let frame = image::load_from_memory_with_format(jpeg, ImageFormat::Jpeg).ok()?.into_rgba8();
    let (width, height) = frame.dimensions();
    let length_ms = length(&head).unwrap_or(0);
    Some(Film { width, height, rgba: frame.into_raw(), length_ms })
}

/// How long an AVI is, in ms, from its main header: how long a frame
/// lasts, and how many there are.
fn length(head: &[u8]) -> Option<u32> {
    let at = find(head, *b"avih")?;
    let word =
        |at: usize| head.get(at..at + 4)?.try_into().ok().map(u32::from_le_bytes).map(u64::from);
    u32::try_from(word(at + 8)? * word(at + 24)? / 1000).ok()
}

/// The JPEG of an AVI's first frame.
fn first_jpeg(head: &[u8]) -> Option<&[u8]> {
    let at =
        find(head, *b"movi").and_then(|movie| Some(movie + find(&head[movie..], *b"00dc")?))?;
    let size = u32::from_le_bytes(head.get(at + 4..at + 8)?.try_into().ok()?) as usize;
    head.get(at + 8..at + 8 + size)
}

fn find(bytes: &[u8], word: [u8; 4]) -> Option<usize> {
    bytes.windows(4).position(|four| four == word)
}

#[cfg(test)]
pub mod tests {
    use std::time::Duration;

    use image::Rgba;
    use image::codecs::jpeg::JpegEncoder;

    use super::*;

    /// An AVI of `frames` frames, 25 a second, each `width` by `height` of
    /// one grey, as far as its first frame.
    pub fn avi((width, height): (u32, u32), frames: u32) -> Vec<u8> {
        let mut jpeg = Vec::new();
        let grey = image::RgbImage::from_pixel(width, height, image::Rgb([90; 3]));
        grey.write_with_encoder(JpegEncoder::new(&mut jpeg)).unwrap();
        let mut avi = b"RIFF....AVI avih8...".to_vec();
        avi.extend(40_000_u32.to_le_bytes());
        avi.extend([0; 12]);
        avi.extend(frames.to_le_bytes());
        avi.extend(b"LIST....movi00dc");
        avi.extend((jpeg.len() as u32).to_le_bytes());
        avi.extend(jpeg);
        avi
    }

    /// What `look` gives once there is something.
    fn waited<T>(mut look: impl FnMut() -> Option<T>) -> T {
        for _ in 0..2_000 {
            if let Some(there) = look() {
                return there;
            }
            thread::sleep(Duration::from_millis(1));
        }
        panic!("nothing came");
    }

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("bek-film-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn a_video_shows_its_first_frame_its_size_and_its_length() {
        let folder = folder("own");
        let file = folder.join("a.avi");
        fs::write(&file, avi((64, 32), 50)).unwrap();
        let (mut films, bell) = (Films::default(), Bell::silent());
        assert!(films.picture(&file, 16, &bell).is_none(), "it is opened first");
        let picture = waited(|| films.picture(&file, 16, &bell));
        assert_eq!(picture.dimensions(), (16, 8));
        let known = films.about(&file, &bell).unwrap();
        assert_eq!((known.size, known.length_ms), ((64, 32), 2_000));
        assert!(bell.rang());
        // Another in its place is looked at anew.
        fs::write(&file, avi((32, 32), 500)).unwrap();
        assert_eq!(waited(|| films.about(&file, &bell).map(|film| film.length_ms)), 20_000);
        assert!(films.about(&folder.join("a.jpg"), &bell).is_none(), "no video");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn another_kind_is_the_embedders_to_open_and_asked_of_once() {
        let folder = folder("others");
        let (good, bad) = (folder.join("a.mp4"), folder.join("b.MP4"));
        fs::write(&good, b"good").unwrap();
        fs::write(&bad, b"bad").unwrap();
        let (told, asked) = mpsc::channel();
        let open: OpenFilm = Arc::new(move |file: &Path| {
            told.send(file.to_owned()).unwrap();
            let rgba = Rgba([1, 2, 3, 255]).0.repeat(8);
            let film = Film { width: 4, height: 2, rgba, length_ms: 7 };
            file.ends_with("a.mp4").then_some(film)
        });
        let (mut films, bell) = (Films { open: Some(open), ..Films::default() }, Bell::silent());
        assert!(films.about(&bad, &bell).is_none() && films.about(&good, &bell).is_none());
        assert_eq!(waited(|| films.picture(&good, 100, &bell)).dimensions(), (4, 2));
        for _ in 0..3 {
            assert!(films.about(&bad, &bell).is_none(), "it is no video after all");
        }
        assert_eq!(asked.try_iter().collect::<Vec<_>>(), [bad, good]);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_frame_let_go_of_for_others_is_read_again() {
        let folder = folder("many");
        let videos: Vec<PathBuf> = (0..6).map(|nth| folder.join(format!("{nth}.avi"))).collect();
        let (mut films, bell) = (Films::default(), Bell::silent());
        for file in &videos {
            fs::write(file, avi((16, 16), 25)).unwrap();
            waited(|| films.picture(file, 16, &bell));
        }
        let frames = |films: &Films| {
            films.known.iter().flat_map(|(_, known)| known).filter(|it| it.first.is_some()).count()
        };
        assert!(frames(&films) <= FRAMES_KEPT);
        assert_eq!(films.about(&videos[0], &bell).map(|film| film.length_ms), Some(1_000));
        waited(|| films.picture(&videos[0], 16, &bell));
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn what_is_no_avi_has_no_frame() {
        assert_eq!((length(b"no"), first_jpeg(b"no")), (None, None));
    }
}
