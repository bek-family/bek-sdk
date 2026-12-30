//! The phone's shared files, for an app whose manifest needs `files`: the
//! folders a person sees (Pictures, Movies, Music, Documents, Download),
//! as Android's shared storage is, under the folder the embedder gives
//! (`Setup::shared`; none, and the app finds no files). A path is relative
//! to it and made of names alone: no root, no `..`, no hidden names, so
//! that no app reaches past it. A file is read whole up to 64 MiB, a part
//! of one up to a megabyte; a picture is decoded by the phone, turned as
//! its EXIF says and fitted within the size asked, and one fitted small is
//! kept for the next time a gallery asks; a video's is its first frame
//! (`films`), and a small one of a photo that has a small copy in it that
//! (`preview`). A photo of very many pixels takes as long to open as a video:
//! it is opened as one is, and there is nothing until then. What is moved goes whole at once,
//! and never over another file. A path that begins with `~/` is one of the
//! app's own files (`private`), reached the same way.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Cursor, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};

use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader, RgbaImage};
use render::Bitmap;

use crate::bindings::bek::phone::files;
use crate::edit::Edits;
use crate::films::{Films, is_film};
use crate::preview;
use crate::private::{Private, own_path};
use crate::state::AppState;

/// The folders a person sees, which the embedder makes in the shared
/// folder.
pub const FOLDERS: [&str; 5] = ["Pictures", "Movies", "Music", "Documents", "Download"];

/// The largest file read whole, and part of one read.
const MAX_FILE: u64 = 64 << 20;
const MAX_PART: u32 = 1 << 20;
/// The longest side a picture is fitted within.
const MAX_SIDE: u32 = 4096;
/// Pictures fitted to this or less are kept, for a gallery's next look.
const KEPT_SIDE: u32 = 512;
/// The most pictures kept so, and the most pixels an app's pictures may
/// hold all told.
const MAX_KEPT: usize = 256;
const MAX_PIXELS: u64 = 32 << 20;
/// A photo of more pixels takes longer to open than a screen may wait.
const MANY: u64 = 24_000_000;

/// The shared folder an app reaches, the small pictures it was given, and
/// those it edits.
#[derive(Default)]
pub struct Shared {
    root: Option<PathBuf>,
    /// The app's own files, beside its store.
    pub(crate) private: Private,
    kept: HashMap<(String, u32), Bitmap>,
    /// How long the device worked at its pictures in the update that runs.
    pub(crate) spent: Duration,
    /// The files its transfers write, by their numbers.
    pub(crate) coming: Vec<(u32, String)>,
    pub(crate) edits: Edits,
    /// The videos it looks at before they play.
    pub(crate) films: Films,
    /// The disk's room as it is told to be, rather than as it is.
    pub(crate) room: Option<(u64, u64)>,
}

impl Shared {
    #[must_use]
    pub fn new(root: Option<PathBuf>) -> Self {
        Self { root, ..Self::default() }
    }

    /// Where `path` is on the phone: `None` when there is no shared folder,
    /// or the path is not made of names alone.
    pub(crate) fn at(&self, path: &str) -> Option<PathBuf> {
        let root = self.root.as_ref()?;
        is_named(path).then(|| root.join(path))
    }

    /// The transfer of that number over, whole or not: the file it was to
    /// write is another now.
    pub(crate) fn came(&mut self, transfer: u32) {
        for (_, path) in self.coming.extract_if(.., |(its, _)| *its == transfer) {
            self.kept.retain(|(kept, _), _| *kept != path);
        }
        self.private.changed();
    }
}

/// Whether `path` is names alone, below where it begins, none of them
/// hidden; or nothing, where it begins.
pub(crate) fn is_named(path: &str) -> bool {
    Path::new(path).components().all(|part| match part {
        Component::Normal(name) => !name.to_string_lossy().starts_with('.'),
        _ => false,
    })
}

impl files::Host for AppState {
    fn list(&mut self, path: String) -> wasmtime::Result<Vec<files::Entry>> {
        let entries = self.shared_at(&path).map(|folder| dated(&folder)).unwrap_or_default();
        let undated = |entry: files::DatedEntry| files::Entry {
            name: entry.name,
            folder: entry.folder,
            size: entry.size,
        };
        Ok(entries.into_iter().map(undated).collect())
    }

    fn dated(&mut self, path: String) -> wasmtime::Result<Vec<files::DatedEntry>> {
        Ok(self.shared_at(&path).map(|folder| dated(&folder)).unwrap_or_default())
    }

    fn rename(&mut self, from: String, to: String) -> wasmtime::Result<bool> {
        if from.is_empty() || to.is_empty() {
            return Ok(false);
        }
        let Some(at) = self.shared_at(&from) else {
            return Ok(false);
        };
        let within = own_path(&from).is_some() == own_path(&to).is_some();
        let Some(new) = self.place_for(&to, if within { 0 } else { length(&at) }) else {
            return Ok(false);
        };
        let renamed = renamed(&at, &new);
        self.shared.private.changed();
        if renamed {
            self.shared.kept.retain(|(kept, _), _| !is_within(kept, &from));
        }
        Ok(renamed)
    }

    fn space(&mut self) -> wasmtime::Result<Option<files::Room>> {
        let told = self.shared.room.map(|(total, free)| files::Room { total, free });
        let own = || self.shared.private.at("");
        let there = |folder: PathBuf| Some(folder.ancestors().find(|it| it.exists())?.to_owned());
        let root = self.shared_at("").or_else(own).and_then(there);
        Ok(root.and_then(|root| told.or_else(|| room(&root))))
    }

    fn read(&mut self, path: String) -> wasmtime::Result<Option<Vec<u8>>> {
        Ok(self.shared_at(&path).and_then(|file| read_whole(&file)))
    }

    fn write(&mut self, path: String, data: Vec<u8>) -> wasmtime::Result<bool> {
        let gone = self.shared_at(&path).map_or(0, |file| length(&file));
        let Some(file) = self.place_in_place_of(&path, data.len() as u64, gone) else {
            return Ok(false);
        };
        let written = File::create(&file).and_then(|mut out| {
            out.write_all(&data)?;
            out.sync_all()
        });
        Ok(self.wrote(&path, written.is_ok()))
    }

    fn append(&mut self, path: String, data: Vec<u8>) -> wasmtime::Result<bool> {
        let Some(file) = self.place_for(&path, data.len() as u64) else {
            return Ok(false);
        };
        let opened = File::options().append(true).create(true).open(&file);
        let written = opened.and_then(|mut out| out.write_all(&data));
        Ok(self.wrote(&path, written.is_ok()))
    }

    fn make_folder(&mut self, path: String) -> wasmtime::Result<bool> {
        let made = self.place_for(&path, 0).map(fs::create_dir);
        Ok(matches!(made, Some(Ok(()))))
    }

    fn remove(&mut self, path: String) -> wasmtime::Result<bool> {
        let Some(at) = self.shared_at(&path).filter(|_| !is_top(&path)) else {
            return Ok(false);
        };
        let removed = if at.is_dir() { fs::remove_dir(&at) } else { fs::remove_file(&at) };
        self.shared.private.changed();
        Ok(self.wrote(&path, removed.is_ok()))
    }

    fn read_part(
        &mut self,
        path: String,
        from: u64,
        len: u32,
    ) -> wasmtime::Result<Option<Vec<u8>>> {
        let Some(file) = self.shared_at(&path) else {
            return Ok(None);
        };
        Ok(read_part(&file, from, len.min(MAX_PART)))
    }

    fn image(&mut self, path: String, max: u32, into: u32) -> wasmtime::Result<Option<u32>> {
        let bitmap = self.fitted(&path, max.clamp(1, MAX_SIDE));
        Ok(bitmap.and_then(|bitmap| self.shown(bitmap, into)))
    }

    fn picture(&mut self, bytes: Vec<u8>, max: u32, into: u32) -> wasmtime::Result<Option<u32>> {
        let decode = |_: &mut Self| decoded(bytes, max.clamp(1, MAX_SIDE));
        let image = self.for_it(decode).map(DynamicImage::into_rgba8);
        let bitmap = image.and_then(|image| crate::host_api::bitmap(image).ok());
        Ok(bitmap.and_then(|bitmap| self.shown(bitmap, into)))
    }

    fn pixels(
        &mut self,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
        into: u32,
    ) -> wasmtime::Result<Option<u32>> {
        let drawn = (width.max(height) <= MAX_SIDE).then(|| Bitmap::from_rgba(width, height, rgba));
        Ok(drawn.flatten().and_then(|bitmap| self.shown(bitmap, into)))
    }

    fn forget_picture(&mut self, picture: u32) -> wasmtime::Result<()> {
        for view in [&mut self.video.view, &mut self.camera.view] {
            _ = view.take_if(|view| *view == picture);
        }
        self.moves.stop(picture);
        self.images.remove(picture);
        Ok(())
    }

    fn dimensions(&mut self, path: String) -> wasmtime::Result<Option<(u32, u32)>> {
        Ok(self.shared_at(&path).and_then(|file| dimensions(&file)))
    }

    fn edited(
        &mut self,
        path: String,
        edit: files::Edit,
        max: u32,
        into: u32,
    ) -> wasmtime::Result<Option<u32>> {
        let Some(file) = self.shared_at(&path) else {
            return Ok(None);
        };
        let max = max.clamp(1, MAX_SIDE);
        let image = self.for_it(|it| it.shared.edits.view((&path, &file), &edit, max));
        let bitmap = image.and_then(|image| crate::host_api::bitmap(image).ok());
        Ok(bitmap.and_then(|bitmap| self.shown(bitmap, into)))
    }

    fn suggested(&mut self, path: String) -> wasmtime::Result<Option<files::Edit>> {
        let file = self.shared_at(&path);
        Ok(file.and_then(|file| self.for_it(|_| crate::edit::suggested(&file))))
    }

    fn save_edited(
        &mut self,
        path: String,
        edit: files::Edit,
        to: String,
    ) -> wasmtime::Result<u32> {
        let bell = self.fetches.bell();
        let ways = self.picture_made_new(&path, &to);
        Ok(ways.map_or(0, |ways| self.shared.edits.save(ways, edit, &bell)))
    }

    fn save_fitted(&mut self, path: String, max: u32, to: String) -> wasmtime::Result<u32> {
        let (max, bell) = (max.clamp(1, MAX_SIDE), self.fetches.bell());
        let ways = self.picture_made_new(&path, &to);
        let open = self.shared.films.open.clone();
        Ok(ways.map_or(0, |ways| self.shared.edits.save_fitted(ways, max, open, &bell)))
    }

    fn saved(&mut self, id: u32) -> wasmtime::Result<Option<bool>> {
        let saved = self.shared.edits.saved(id);
        if saved.is_some() {
            self.shared.private.changed();
        }
        Ok(saved)
    }
}

impl AppState {
    /// `bitmap` among the app's pictures, in the place of `into`, if that is
    /// one: its number; none past the pixels an app may hold.
    pub(crate) fn shown(&mut self, bitmap: Bitmap, into: u32) -> Option<u32> {
        let pixels = |(width, height): (f32, f32)| width as u64 * height as u64;
        let gone = self.images.size(into).map_or(0, pixels);
        let come = u64::from(bitmap.width()) * u64::from(bitmap.height());
        if (self.images.pixels() + come).saturating_sub(gone) > MAX_PIXELS {
            return None;
        }
        if self.images.replace(into, bitmap.clone()) {
            return Some(into);
        }
        Some(self.images.insert(bitmap))
    }

    /// Where the picture at `path` is, and where one made of it goes, a new
    /// file at `to`; none when there is none, or something is there.
    fn picture_made_new(&mut self, path: &str, to: &str) -> Option<(PathBuf, PathBuf)> {
        let (from, new) = (self.shared_at(path)?, self.place_for(to, 0)?);
        (from.is_file() && new.symlink_metadata().is_err()).then_some((from, new))
    }

    /// The picture at `path`, or the video's first frame, fitted within
    /// `max` pixels a side: kept from before, or decoded now, and kept when
    /// it is small.
    fn fitted(&mut self, path: &str, max: u32) -> Option<Bitmap> {
        let key = (path.to_owned(), max);
        if let Some(bitmap) = self.shared.kept.get(&key) {
            return Some(bitmap.clone());
        }
        let file = self.shared_at(path)?;
        let picture = if is_film(&file) {
            self.shared.films.picture(&file, max, &self.fetches.bell())?
        } else if let Some(copy) = small_copy(&file, max) {
            copy.into_rgba8()
        } else if lies(&file).is_some_and(|(size, _)| pixels(size) > MANY) {
            self.shared.films.picture(&file, max, &self.fetches.bell())?
        } else {
            self.for_it(|_| picture_of(&file, Some(max)))?
        };
        let bitmap = crate::host_api::bitmap(picture).ok()?;
        if max <= KEPT_SIDE && self.shared.kept.len() < MAX_KEPT {
            self.shared.kept.insert(key, bitmap.clone());
        }
        Some(bitmap)
    }

    /// `work` done for the app while it waits, in none of the time it has.
    fn for_it<T>(&mut self, work: impl FnOnce(&mut Self) -> T) -> T {
        let began = Instant::now();
        let done = work(self);
        self.shared.spent += began.elapsed();
        done
    }

    /// Where `path` of the shared files is, for an app that may reach them;
    /// or of the app's own.
    pub(crate) fn shared_at(&self, path: &str) -> Option<PathBuf> {
        match own_path(path) {
            Some(own) => self.shared.private.at(own),
            None if self.may("files") => self.shared.at(path),
            None => None,
        }
    }

    /// Where `path` is, for `bytes` more to be written there: none for the
    /// top, or past what the app's own files may hold.
    pub(crate) fn place_for(&mut self, path: &str, bytes: u64) -> Option<PathBuf> {
        self.place_in_place_of(path, bytes, 0)
    }

    /// The same, `gone` bytes there written over.
    fn place_in_place_of(&mut self, path: &str, bytes: u64, gone: u64) -> Option<PathBuf> {
        let at = self.shared_at(path).filter(|_| !is_top(path))?;
        let taken = own_path(path).is_none() || self.shared.private.takes(bytes, gone);
        taken.then_some(at)
    }

    /// The file at `path` is another than before, when what was done to it
    /// was `done`, which this gives back: what was kept of it is not it.
    pub(crate) fn wrote(&mut self, path: &str, done: bool) -> bool {
        if !done {
            self.shared.private.changed();
        }
        self.shared.kept.retain(|(kept, _), _| kept != path);
        done
    }
}

/// Whether `path` is where the shared files, or the app's own, begin.
fn is_top(path: &str) -> bool {
    path.is_empty() || own_path(path).is_some_and(str::is_empty)
}

/// How many bytes the file at `path` holds; 0 for none.
fn length(path: &Path) -> u64 {
    path.symlink_metadata().ok().filter(fs::Metadata::is_file).map_or(0, |file| file.len())
}

/// What is in `folder`, by name: what is hidden, or cannot be read, left
/// out.
fn dated(folder: &Path) -> Vec<files::DatedEntry> {
    let entry = |entry: fs::DirEntry| {
        let name = entry.file_name().into_string().ok()?;
        let meta = entry.metadata().ok()?;
        let folder = meta.is_dir();
        let since = meta.modified().ok().and_then(|at| at.duration_since(UNIX_EPOCH).ok());
        let changed_millis =
            since.and_then(|since| i64::try_from(since.as_millis()).ok()).unwrap_or(0);
        let size = if folder { 0 } else { meta.len() };
        (!name.starts_with('.')).then_some(files::DatedEntry { name, folder, size, changed_millis })
    };
    let found = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut entries: Vec<files::DatedEntry> = found.filter_map(entry).collect();
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    entries
}

/// What is at `from` made to be at `to`, unless something is there: not
/// over it. Whether it was. A folder is not moved into itself, which the
/// phone's disk refuses.
fn renamed(from: &Path, to: &Path) -> bool {
    to.symlink_metadata().is_err() && fs::rename(from, to).is_ok()
}

/// Whether `path` is `folder` or in it.
fn is_within(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// The room of the disk `folder` is on, all of it and what an app may still
/// fill.
#[cfg(unix)]
fn room(folder: &Path) -> Option<files::Room> {
    let disk = rustix::fs::statvfs(folder).ok()?;
    let block = disk.f_frsize;
    Some(files::Room { total: disk.f_blocks * block, free: disk.f_bavail * block })
}

#[cfg(not(unix))]
fn room(_folder: &Path) -> Option<files::Room> {
    None
}

/// The file at `path`, whole, if it is not too big.
pub(crate) fn read_whole(path: &Path) -> Option<Vec<u8>> {
    let file = File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() || file.metadata().ok()?.len() > MAX_FILE {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MAX_FILE).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// `len` bytes of the file at `path` from byte `from`, or as many as there
/// are.
fn read_part(path: &Path, from: u64, len: u32) -> Option<Vec<u8>> {
    let mut file = File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut bytes = Vec::new();
    file.take(u64::from(len)).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// The picture at `path`, turned as its EXIF says, and fitted within `max`
/// pixels a side, or whole where there is none, to be edited.
pub(crate) fn picture_of(path: &Path, max: Option<u32>) -> Option<RgbaImage> {
    let bytes = read_whole(path)?;
    let image = match max {
        Some(max) => decoded(bytes, max),
        None => opened(bytes).map(|(image, turned)| upright(image, turned)),
    };
    Some(image?.into_rgba8())
}

/// The picture `bytes` are, a PNG or a JPEG, turned and fitted so.
pub(crate) fn decoded(bytes: Vec<u8>, max: u32) -> Option<DynamicImage> {
    let (image, turned) = opened(bytes)?;
    Some(upright(fitted(image, max), turned))
}

fn fitted(image: DynamicImage, max: u32) -> DynamicImage {
    if image.width().max(image.height()) <= max { image } else { image.thumbnail(max, max) }
}

/// The picture `bytes` are, as it lies, and how it is to be turned, as its
/// EXIF says.
fn opened(bytes: Vec<u8>) -> Option<(DynamicImage, Orientation)> {
    let mut decoder =
        ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?.into_decoder().ok()?;
    let turned = decoder.orientation().ok()?;
    Some((DynamicImage::from_decoder(decoder).ok()?, turned))
}

fn upright(mut image: DynamicImage, turned: Orientation) -> DynamicImage {
    image.apply_orientation(turned);
    image
}

/// The picture at `path` fitted within `max` pixels a side, made of the small
/// copy in its file, if it has one as large.
fn small_copy(path: &Path, max: u32) -> Option<DynamicImage> {
    let (size, turned) = lies(path)?;
    Some(upright(fitted(preview::of(path, size, max)?, max), turned))
}

/// How wide and high the picture at `path` is as it is shown, read from its
/// start.
fn dimensions(path: &Path) -> Option<(u32, u32)> {
    let ((width, height), turned) = lies(path)?;
    let on_its_side = matches!(
        turned,
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    );
    Some(if on_its_side { (height, width) } else { (width, height) })
}

/// How wide and high it lies in its file, and how it is to be turned.
fn lies(path: &Path) -> Option<((u32, u32), Orientation)> {
    let mut decoder =
        ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_decoder().ok()?;
    let turned = decoder.orientation().ok()?;
    Some((decoder.dimensions(), turned))
}

fn pixels((width, height): (u32, u32)) -> u64 {
    u64::from(width) * u64::from(height)
}

#[cfg(test)]
mod tests {
    use super::files::Host as _;
    use render::{Canvas, Rect};

    use super::*;

    #[test]
    fn only_names_under_the_shared_folder_are_reached() {
        let shared = Shared::new(Some(PathBuf::from("/data/user/shared")));
        assert_eq!(
            shared.at("Pictures/a.jpg"),
            Some(PathBuf::from("/data/user/shared/Pictures/a.jpg"))
        );
        assert_eq!(shared.at(""), Some(PathBuf::from("/data/user/shared/")));
        for outside in ["../system/pin.json", "/etc/passwd", "Pictures/../../x", ".hidden", "./a"] {
            assert_eq!(shared.at(outside), None, "{outside}");
        }
        assert_eq!(Shared::new(None).at("Pictures"), None);
    }

    #[test]
    fn an_apps_own_files_are_written_part_by_part_and_need_no_files() {
        let data = std::env::temp_dir().join(format!("bek-own-files-{}", std::process::id()));
        let mut app = crate::calls::tests::state(&["storage"]);
        assert!(!app.write("~/a".to_owned(), b"one".to_vec()).unwrap(), "it has none yet");
        app.shared.private = Private::new(&data);
        app.shared.root = Some(data.join("shared"));
        assert!(!app.append("a".to_owned(), b"one".to_vec()).unwrap(), "a shared file");
        assert!(app.make_folder("~/media".to_owned()).unwrap());
        for part in [&b"one, "[..], b"two"] {
            assert!(app.append("~/media/a".to_owned(), part.to_vec()).unwrap());
        }
        assert_eq!(app.read("~/media/a".to_owned()).unwrap().unwrap(), b"one, two");
        assert!(app.rename("~/media/a".to_owned(), "~/b".to_owned()).unwrap());
        let names = |app: &mut AppState, path: &str| {
            let entries = app.list(path.to_owned()).unwrap().into_iter();
            entries.map(|entry| entry.name).collect::<Vec<_>>()
        };
        assert_eq!(names(&mut app, "~/"), ["b", "media"]);
        assert_eq!(names(&mut app, ""), Vec::<String>::new());
        assert!(app.space().unwrap().is_some());
        assert!(!app.remove("~/".to_owned()).unwrap() && app.remove("~/b".to_owned()).unwrap());
        assert_eq!(app.shared.private.room(), 1 << 30);
        fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn a_picture_an_app_drew_is_shown_in_anothers_place_and_let_go() {
        let mut app = crate::calls::tests::state(&[]);
        let drawn = |app: &mut AppState, side: u32, into| {
            app.pixels(side, side, vec![9; (side * side * 4) as usize], into).unwrap()
        };
        let one = drawn(&mut app, 2, 0).unwrap();
        assert_eq!(drawn(&mut app, 3, one), Some(one));
        assert_eq!(app.images.size(one), Some((3.0, 3.0)));
        assert_eq!(app.pixels(2, 2, vec![9; 15], 0).unwrap(), None, "too few");
        let large = drawn(&mut app, 4096, 0).unwrap();
        let other = drawn(&mut app, 4095, 0).unwrap();
        assert_eq!(drawn(&mut app, 4096, 0), None, "there is no more room");
        assert_eq!(drawn(&mut app, 4096, large), Some(large), "in its own place there is");
        app.forget_picture(large).unwrap();
        assert!(app.images.get(large).is_none() && drawn(&mut app, 4095, 0).is_some());
        assert!(app.images.get(other).is_some());
    }

    #[test]
    fn a_file_is_moved_whole_but_never_over_another() {
        let folder = std::env::temp_dir().join(format!("bek-renamed-{}", std::process::id()));
        fs::create_dir_all(folder.join("in")).unwrap();
        fs::write(folder.join("a.txt"), b"one").unwrap();
        fs::write(folder.join("b.txt"), b"two").unwrap();
        assert!(!renamed(&folder.join("a.txt"), &folder.join("b.txt")), "b.txt is there");
        assert!(renamed(&folder.join("a.txt"), &folder.join("in/a.txt")));
        assert!(!renamed(&folder.join("a.txt"), &folder.join("c.txt")), "it is gone");
        assert!(!renamed(&folder.join("in"), &folder.join("in/in")), "not into itself");
        let names: Vec<String> = dated(&folder).into_iter().map(|entry| entry.name).collect();
        assert_eq!(names, ["b.txt", "in"]);
        assert!(dated(&folder)[0].changed_millis > 1_700_000_000_000);
        assert_eq!(fs::read(folder.join("in/a.txt")).unwrap(), b"one");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn what_is_kept_of_a_folder_is_what_is_in_it() {
        assert!(is_within("Pictures/a/b.png", "Pictures/a"));
        assert!(is_within("Pictures/a", "Pictures/a"));
        assert!(!is_within("Pictures/ab.png", "Pictures/a"));
    }

    #[test]
    fn a_photo_is_shown_small_by_the_copy_in_it_and_large_by_itself() {
        let shared = std::env::temp_dir().join(format!("bek-copies-{}", std::process::id()));
        fs::create_dir_all(&shared).unwrap();
        let photo = preview::tests::photo("shown", (800, 600), (320, 240));
        fs::rename(&photo, shared.join("a.jpg")).unwrap();
        let mut app = crate::calls::tests::state(&["files"]);
        app.shared = Shared::new(Some(shared.clone()));
        let mut light = |max| {
            let shown = app.fitted("a.jpg", max).expect("it is there");
            let mut canvas = Canvas::new(shown.width(), shown.height());
            let whole = Rect::new(0.0, 0.0, shown.width() as f32, shown.height() as f32);
            canvas.draw_bitmap(&shown, whole, 1.0);
            canvas.pixel(9, 9).unwrap().red
        };
        assert!(light(160) < 60, "the dark copy, fitted");
        assert!(light(600) > 180, "the photo itself: the copy is too small");
        fs::remove_dir_all(shared).unwrap();
    }

    #[test]
    fn a_photo_of_very_many_pixels_comes_when_it_is_opened() {
        let shared = std::env::temp_dir().join(format!("bek-many-{}", std::process::id()));
        fs::create_dir_all(&shared).unwrap();
        image::GrayImage::new(6_200, 4_000).save(shared.join("a.png")).unwrap();
        let mut app = crate::calls::tests::state(&["files"]);
        app.shared = Shared::new(Some(shared.clone()));
        assert!(app.fitted("a.png", 620).is_none(), "nobody waits for it");
        let shown = (0..6_000).find_map(|_| {
            std::thread::sleep(Duration::from_millis(5));
            app.fitted("a.png", 620)
        });
        let bitmap = shown.expect("it was opened");
        assert_eq!((bitmap.width(), bitmap.height()), (620, 400));
        fs::remove_dir_all(shared).unwrap();
    }

    #[test]
    fn a_picture_is_fitted_within_its_size() {
        let folder = std::env::temp_dir().join(format!("bek-files-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("wide.png");
        RgbaImage::new(400, 100).save(&path).unwrap();
        assert_eq!(dimensions(&path), Some((400, 100)));
        assert_eq!(picture_of(&path, Some(100)).unwrap().dimensions(), (100, 25));
        assert_eq!(read_part(&path, 1, 3).unwrap(), b"PNG");
    }
}
