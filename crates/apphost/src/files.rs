//! The phone's shared files, for an app whose manifest needs `files`: the
//! folders a person sees (Pictures, Movies, Music, Documents, Download),
//! as Android's shared storage is, under the folder the embedder gives
//! (`Setup::shared`; none, and the app finds no files). A path is relative
//! to it and made of names alone: no root, no `..`, no hidden names, so
//! that no app reaches past it. A file is read whole up to 64 MiB, a part
//! of one up to a megabyte; a picture is decoded by the phone, turned as
//! its EXIF says and fitted within the size asked, and one fitted small is
//! kept for the next time a gallery asks.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Cursor, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};

use image::{DynamicImage, ImageDecoder, ImageReader};
use render::Bitmap;

use crate::bindings::bek::phone::files;
use crate::state::AppState;

/// The folders a person sees, which the embedder makes in the shared
/// folder.
pub const FOLDERS: [&str; 5] = ["Pictures", "Movies", "Music", "Documents", "Download"];

/// The largest file read whole, and part of one read.
const MAX_FILE: u64 = 64 << 20;
const MAX_PART: u32 = 1 << 20;
/// Pictures fitted to this or less are kept, for a gallery's next look.
const KEPT_SIDE: u32 = 512;
/// The most pictures kept so, and the most pixels an app's pictures may
/// hold all told.
const MAX_KEPT: usize = 256;
const MAX_PIXELS: u64 = 32 << 20;

/// The shared folder an app reaches, and the small pictures it was given.
#[derive(Default)]
pub struct Shared {
    root: Option<PathBuf>,
    kept: HashMap<(String, u32), Bitmap>,
}

impl Shared {
    #[must_use]
    pub fn new(root: Option<PathBuf>) -> Self {
        Self { root, kept: HashMap::new() }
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
        let Some(folder) = self.shared_at(&path) else {
            return Ok(Vec::new());
        };
        let mut entries: Vec<files::Entry> = fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                let meta = entry.metadata().ok()?;
                let folder = meta.is_dir();
                (!name.starts_with('.')).then_some(files::Entry {
                    name,
                    folder,
                    size: if folder { 0 } else { meta.len() },
                })
            })
            .collect();
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(entries)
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
        let Some(bitmap) = self.fitted(&path, max.clamp(1, 4096)) else {
            return Ok(None);
        };
        let pixels = u64::from(bitmap.width()) * u64::from(bitmap.height());
        if self.images.pixels() + pixels > MAX_PIXELS {
            return Ok(None);
        }
        if self.images.replace(into, bitmap.clone()) {
            return Ok(Some(into));
        }
        Ok(Some(self.images.insert(bitmap)))
    }
}

impl AppState {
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

/// The picture `bytes` are, a PNG or a JPEG, turned and fitted so.
pub(crate) fn decoded(bytes: Vec<u8>, max: u32) -> Option<DynamicImage> {
    let mut decoder =
        ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?.into_decoder().ok()?;
    let orientation = decoder.orientation().ok()?;
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    image.apply_orientation(orientation);
    if image.width() > max || image.height() > max {
        image = image.thumbnail(max, max);
    }
    Some(image)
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
    fn a_picture_is_fitted_within_its_size() {
        let folder = std::env::temp_dir().join(format!("bek-files-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("wide.png");
        image::RgbaImage::new(400, 100).save(&path).unwrap();
        let bitmap = picture(&path, 100).unwrap();
        assert_eq!((bitmap.width(), bitmap.height()), (100, 25));
        assert_eq!(read_part(&path, 1, 3).unwrap(), b"PNG");
    }
}
