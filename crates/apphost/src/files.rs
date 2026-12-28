//! The phone's shared files, for an app whose manifest needs `files`: the
//! folders a person sees (Pictures, Movies, Music, Documents, Download),
//! as Android's shared storage is, under the folder the embedder gives
//! (`Setup::shared`; none, and the app finds no files). A path is relative
//! to it and made of names alone: no root, no `..`, no hidden names, so
//! that no app reaches past it. A file is read whole up to 64 MiB, a part
//! of one up to a megabyte; a picture is decoded by the phone, turned as
//! its EXIF says and fitted within the size asked, and one fitted small is
//! kept for the next time a gallery asks. What is moved goes whole at once,
//! and never over another file.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Cursor, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader, RgbaImage};
use render::Bitmap;

use crate::bindings::bek::phone::files;
use crate::edit::Edits;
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

/// The shared folder an app reaches, the small pictures it was given, and
/// those it edits.
#[derive(Default)]
pub struct Shared {
    root: Option<PathBuf>,
    kept: HashMap<(String, u32), Bitmap>,
    pub(crate) edits: Edits,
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
        let relative = Path::new(path);
        let names = relative.components().all(|part| match part {
            Component::Normal(name) => !name.to_string_lossy().starts_with('.'),
            _ => false,
        });
        (names || path.is_empty()).then(|| root.join(relative))
    }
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
        let (Some(at), Some(new)) = (self.shared_at(&from), self.shared_at(&to)) else {
            return Ok(false);
        };
        let renamed = renamed(&at, &new);
        if renamed {
            self.shared.kept.retain(|(kept, _), _| !is_within(kept, &from));
        }
        Ok(renamed)
    }

    fn space(&mut self) -> wasmtime::Result<Option<files::Room>> {
        let told = self.shared.room.map(|(total, free)| files::Room { total, free });
        Ok(self.shared_at("").and_then(|root| told.or_else(|| room(&root))))
    }

    fn read(&mut self, path: String) -> wasmtime::Result<Option<Vec<u8>>> {
        Ok(self.shared_at(&path).and_then(|file| read_whole(&file)))
    }

    fn write(&mut self, path: String, data: Vec<u8>) -> wasmtime::Result<bool> {
        let Some(file) = self.shared_at(&path).filter(|_| !path.is_empty()) else {
            return Ok(false);
        };
        let written = File::create(&file).and_then(|mut out| {
            out.write_all(&data)?;
            out.sync_all()
        });
        self.shared.kept.retain(|(kept, _), _| *kept != path);
        Ok(written.is_ok())
    }

    fn make_folder(&mut self, path: String) -> wasmtime::Result<bool> {
        let made = self.shared_at(&path).filter(|_| !path.is_empty()).map(fs::create_dir);
        Ok(matches!(made, Some(Ok(()))))
    }

    fn remove(&mut self, path: String) -> wasmtime::Result<bool> {
        let Some(at) = self.shared_at(&path).filter(|_| !path.is_empty()) else {
            return Ok(false);
        };
        let removed = if at.is_dir() { fs::remove_dir(&at) } else { fs::remove_file(&at) };
        self.shared.kept.retain(|(kept, _), _| *kept != path);
        Ok(removed.is_ok())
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
        let image = decoded(bytes, max.clamp(1, MAX_SIDE)).map(DynamicImage::into_rgba8);
        let bitmap = image.and_then(|image| crate::host_api::bitmap(image).ok());
        Ok(bitmap.and_then(|bitmap| self.shown(bitmap, into)))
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
        let image = self.shared.edits.view((&path, &file), &edit, max);
        let bitmap = image.and_then(|image| crate::host_api::bitmap(image).ok());
        Ok(bitmap.and_then(|bitmap| self.shown(bitmap, into)))
    }

    fn suggested(&mut self, path: String) -> wasmtime::Result<Option<files::Edit>> {
        Ok(self.shared_at(&path).and_then(|file| crate::edit::suggested(&file)))
    }

    fn save_edited(
        &mut self,
        path: String,
        edit: files::Edit,
        to: String,
    ) -> wasmtime::Result<u32> {
        let (Some(from), Some(new)) = (self.shared_at(&path), self.shared_at(&to)) else {
            return Ok(0);
        };
        let fits = from.is_file() && !to.is_empty() && new.symlink_metadata().is_err();
        Ok(if fits { self.shared.edits.save(from, edit, new) } else { 0 })
    }

    fn saved(&mut self, id: u32) -> wasmtime::Result<Option<bool>> {
        Ok(self.shared.edits.saved(id))
    }
}

impl AppState {
    /// `bitmap` among the app's pictures, in the place of `into`, if that is
    /// one: its number; none past the pixels an app may hold.
    fn shown(&mut self, bitmap: Bitmap, into: u32) -> Option<u32> {
        let pixels = u64::from(bitmap.width()) * u64::from(bitmap.height());
        if self.images.pixels() + pixels > MAX_PIXELS {
            return None;
        }
        if self.images.replace(into, bitmap.clone()) {
            return Some(into);
        }
        Some(self.images.insert(bitmap))
    }

    /// The picture at `path` fitted within `max` pixels a side: kept from
    /// before, or decoded now, and kept when it is small.
    fn fitted(&mut self, path: &str, max: u32) -> Option<Bitmap> {
        let key = (path.to_owned(), max);
        if let Some(bitmap) = self.shared.kept.get(&key) {
            return Some(bitmap.clone());
        }
        let bitmap = self.shared_at(path).and_then(|file| picture(&file, max))?;
        if max <= KEPT_SIDE && self.shared.kept.len() < MAX_KEPT {
            self.shared.kept.insert(key, bitmap.clone());
        }
        Some(bitmap)
    }

    /// Where `path` of the shared files is, for an app that may reach them.
    pub(crate) fn shared_at(&self, path: &str) -> Option<PathBuf> {
        if self.may("files") { self.shared.at(path) } else { None }
    }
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

/// The picture at `path`, turned as its EXIF says and fitted within `max`
/// pixels a side.
fn picture(path: &Path, max: u32) -> Option<Bitmap> {
    let rgba = decoded(read_whole(path)?, max)?.into_rgba8();
    let (width, height) = rgba.dimensions();
    Bitmap::from_rgba(width, height, rgba.into_raw())
}

/// The same, or whole where there is no `max`, to be edited.
pub(crate) fn picture_of(path: &Path, max: Option<u32>) -> Option<RgbaImage> {
    let bytes = read_whole(path)?;
    let image = match max {
        Some(max) => decoded(bytes, max),
        None => upright(bytes),
    };
    Some(image?.into_rgba8())
}

/// The picture `bytes` are, a PNG or a JPEG, turned and fitted so.
pub(crate) fn decoded(bytes: Vec<u8>, max: u32) -> Option<DynamicImage> {
    let image = upright(bytes)?;
    let fits = image.width() <= max && image.height() <= max;
    Some(if fits { image } else { image.thumbnail(max, max) })
}

/// The picture `bytes` are, whole, turned as its EXIF says.
fn upright(bytes: Vec<u8>) -> Option<DynamicImage> {
    let mut decoder =
        ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?.into_decoder().ok()?;
    let orientation = decoder.orientation().ok()?;
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    image.apply_orientation(orientation);
    Some(image)
}

/// How wide and high the picture at `path` is as it is shown, read from its
/// start.
fn dimensions(path: &Path) -> Option<(u32, u32)> {
    let mut decoder =
        ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_decoder().ok()?;
    let turned = matches!(
        decoder.orientation().ok()?,
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    );
    let (width, height) = decoder.dimensions();
    Some(if turned { (height, width) } else { (width, height) })
}

#[cfg(test)]
mod tests {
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
    fn a_picture_is_fitted_within_its_size() {
        let folder = std::env::temp_dir().join(format!("bek-files-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("wide.png");
        RgbaImage::new(400, 100).save(&path).unwrap();
        assert_eq!(dimensions(&path), Some((400, 100)));
        let bitmap = picture(&path, 100).unwrap();
        assert_eq!((bitmap.width(), bitmap.height()), (100, 25));
        assert_eq!(read_part(&path, 1, 3).unwrap(), b"PNG");
    }
}
