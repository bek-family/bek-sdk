//! What one app shares with another (`share`): words and files, which the
//! embedder shows after the app's update and asks the person who is to have
//! them, of the apps that take them ([`Offer::is_taken_by`]). A file goes as
//! a copy among the own files of the app that takes it ([`share_into`]), so
//! that neither app ever reaches the other's: a copy of its own even where
//! the disk could give the one file two names, as what is written to either
//! would then be in both. The disk copies only the file's map where it can.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use image::RgbaImage;
use package::Manifest;
use render::Bitmap;

use crate::bindings::bek::phone::share as wit;
use crate::files::picture_of;
use crate::films::{OpenFilm, first_frame, is_film};
use crate::pick::copy_into;
use crate::private::{Private, own_folder};
use crate::state::AppState;

/// The longest words shared, and the most files at once.
const MAX_WORDS: usize = 64 << 10;
const MAX_FILES: usize = 100;
/// The longest name a file is shared under, in bytes: a copy that is not
/// whole yet has more of its own.
const MAX_NAME: usize = 200;
/// The folder of an app's own files what is shared with it is put in.
const FOLDER: &str = "shared";
/// The ends of the names of pictures.
const PICTURES: [&str; 8] = ["jpg", "jpeg", "png", "webp", "gif", "bmp", "heic", "avif"];

/// What an app shares, for the person to say with whom.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Offer {
    pub words: Option<String>,
    pub files: Vec<Offered>,
}

/// A file shared: where it is on the phone, and what it is called.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offered {
    pub at: PathBuf,
    pub name: String,
}

impl Offered {
    /// The file at `at`, called `name`; as it is there, for an empty one.
    #[must_use]
    pub fn new(at: PathBuf, name: String) -> Self {
        let own = || at.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let name = if name.is_empty() { own() } else { name };
        Self { at, name }
    }
}

/// What an app is given.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Given {
    pub words: Option<String>,
    /// Each file's path as the app names it, one of its own (`~/…`), and
    /// what it is called.
    pub files: Vec<(String, String)>,
}

impl Offer {
    /// Whether the app of `manifest` takes all of it: each of its files, the
    /// words beside them being what is written under them; or, with no file,
    /// its words.
    #[must_use]
    pub fn is_taken_by(&self, manifest: &Manifest) -> bool {
        if self.files.is_empty() {
            return self.words.is_some() && manifest.takes("words");
        }
        self.files.iter().all(|file| manifest.takes(kind_of(&file.name)))
    }
}

/// What kind the file `name` is, of [`Manifest::SHARED`].
#[must_use]
pub fn kind_of(name: &str) -> &'static str {
    let path = Path::new(name);
    let end = path.extension().and_then(|end| end.to_str()).unwrap_or_default();
    if is_film(path) {
        "videos"
    } else if PICTURES.iter().any(|known| end.eq_ignore_ascii_case(known)) {
        "pictures"
    } else {
        "files"
    }
}

/// The picture `file` is, or the video's first frame, as `open` opens it when
/// it is not the camera's, fitted within `max` pixels a side; none of a file
/// that is neither. It takes a moment.
#[must_use]
pub fn small_picture(file: &Offered, open: Option<&OpenFilm>, max: u32) -> Option<Bitmap> {
    let picture: RgbaImage = match kind_of(&file.name) {
        "videos" => first_frame(&file.at, open, max)?,
        "pictures" => picture_of(&file.at, Some(max))?,
        _ => return None,
    };
    let (width, height) = picture.dimensions();
    Bitmap::from_rgba(width, height, picture.into_raw())
}

/// `files` copied among the own files of the app whose store is in `data`,
/// each under its name in a new folder of `~/shared`: their paths as the app
/// names them, and what they are called. What was left there of before is gone `anew`, which is for an
/// app that is not running. It takes as long as the files are large.
///
/// # Errors
///
/// When the app's own files have no room for them (`StorageFull`), or one
/// cannot be read or written: none of them is there then.
pub fn share_into(data: &Path, files: &[Offered], anew: bool) -> io::Result<Vec<(String, String)>> {
    let shared = own_folder(data).join(FOLDER);
    if anew && shared.exists() {
        fs::remove_dir_all(&shared)?;
    }
    let mut bytes = 0;
    for file in files {
        bytes += fs::metadata(&file.at)?.len();
    }
    if !Private::new(data).takes(bytes, 0) {
        return Err(io::ErrorKind::StorageFull.into());
    }
    let (number, folder) = new_folder(&shared)?;
    let copied = |file: &Offered| {
        let name = copy_into(&file.at, &folder, &file.name)?;
        Ok((format!("~/{FOLDER}/{number}/{name}"), file.name.clone()))
    };
    let paths: io::Result<Vec<(String, String)>> = files.iter().map(copied).collect();
    paths.inspect_err(|_| {
        let _ = fs::remove_dir_all(&folder);
    })
}

/// The first folder of `shared` not there yet, made: its number and where
/// it is.
fn new_folder(shared: &Path) -> io::Result<(u32, PathBuf)> {
    fs::create_dir_all(shared)?;
    for number in 1..=u32::MAX {
        let folder = shared.join(number.to_string());
        match fs::create_dir(&folder) {
            Ok(()) => return Ok((number, folder)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

impl wit::Host for AppState {
    fn offer(&mut self, content: wit::Content) -> wasmtime::Result<bool> {
        let words = content.words.filter(|words| !words.trim().is_empty());
        let fits = words.as_ref().is_none_or(|words| words.len() <= MAX_WORDS);
        let offered = |file: wit::File| {
            let at = self.shared_at(&file.path)?;
            let is_there = at.symlink_metadata().is_ok_and(|meta| meta.is_file());
            (is_there && file.name.len() <= MAX_NAME).then(|| Offered::new(at, file.name))
        };
        let files: Option<Vec<Offered>> = match content.files.len() {
            0..=MAX_FILES => content.files.into_iter().map(offered).collect(),
            _ => None,
        };
        let Some(files) = files.filter(|files| fits && !(files.is_empty() && words.is_none()))
        else {
            return Ok(false);
        };
        self.requests.share = Some(Offer { words, files });
        Ok(true)
    }

    fn given(&mut self) -> wasmtime::Result<Option<wit::Content>> {
        let Some(Given { words, files }) = self.given.take() else {
            return Ok(None);
        };
        let files = files.into_iter().map(|(path, name)| wit::File { path, name }).collect();
        Ok(Some(wit::Content { words, files }))
    }
}

#[cfg(test)]
mod tests {
    use super::wit::Host as _;
    use super::*;
    use crate::calls::tests::state;
    use crate::files::Shared;

    /// An empty folder of the temporary one, for the test `name`.
    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("bek-share-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn of(path: &Path) -> Offered {
        Offered::new(path.to_owned(), String::new())
    }

    fn content(words: Option<&str>, files: &[&str]) -> wit::Content {
        let file = |path: &&str| wit::File { path: (*path).to_owned(), name: String::new() };
        let files = files.iter().map(file).collect();
        wit::Content { words: words.map(str::to_owned), files }
    }

    #[test]
    fn an_app_shares_its_own_files_and_the_shared_ones_it_may_reach_and_no_others() {
        let root = folder("offer");
        fs::create_dir_all(root.join("shared/Pictures")).unwrap();
        fs::write(root.join("shared/Pictures/a.jpg"), b"a").unwrap();
        fs::create_dir_all(own_folder(&root)).unwrap();
        fs::write(own_folder(&root).join("b.pdf"), b"b").unwrap();
        let mut app = state(&["storage"]);
        app.shared = Shared::new(Some(root.join("shared")));
        app.shared.private = Private::new(&root);
        assert!(app.offer(content(None, &["~/b.pdf"])).unwrap());
        let files = vec![of(&own_folder(&root).join("b.pdf"))];
        assert_eq!(app.requests.share.take(), Some(Offer { words: None, files }));
        let refused = |app: &mut AppState, path: &str| !app.offer(content(None, &[path])).unwrap();
        assert!(refused(&mut app, "Pictures/a.jpg"), "it needs no files");
        app.needs.push("files".to_owned());
        assert!(app.offer(content(Some("Look"), &["Pictures/a.jpg"])).unwrap());
        assert_eq!(app.requests.share.take().unwrap().words.as_deref(), Some("Look"));
        for path in ["~/../account", "/etc/passwd", "Pictures", "~/none", "~/", ""] {
            assert!(refused(&mut app, path), "{path}");
        }
        assert_eq!(app.requests.share, None);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn nothing_and_too_much_are_not_shared() {
        let mut app = state(&[]);
        assert!(!app.offer(content(None, &[])).unwrap());
        assert!(!app.offer(content(Some(" \n"), &[])).unwrap(), "blank");
        assert!(!app.offer(content(Some(&"a".repeat(MAX_WORDS + 1)), &[])).unwrap());
        assert!(!app.offer(content(None, &["~/a"; MAX_FILES + 1])).unwrap());
        assert_eq!(app.requests.share, None);
        assert!(app.offer(content(Some("Hello"), &[])).unwrap());
    }

    #[test]
    fn an_app_is_offered_what_it_takes_each_file_of() {
        let taking = |takes: &[&str]| {
            let mut manifest = Manifest::named("chat", "1");
            manifest.takes = takes.iter().map(|&kind| kind.to_owned()).collect();
            manifest
        };
        let offer = |words: Option<&str>, files: &[&str]| Offer {
            words: words.map(str::to_owned),
            files: files.iter().map(|file| of(Path::new(file))).collect(),
        };
        let words = offer(Some("Hello"), &[]);
        assert!(words.is_taken_by(&taking(&["words"])) && !words.is_taken_by(&taking(&["files"])));
        let photo = offer(Some("Look"), &["a.JPG"]);
        assert!(photo.is_taken_by(&taking(&["pictures"])), "the words are written under it");
        assert!(!photo.is_taken_by(&taking(&["words", "videos"])));
        let both = offer(None, &["a.jpg", "b.mp4"]);
        assert!(!both.is_taken_by(&taking(&["pictures"])));
        assert!(both.is_taken_by(&taking(&["pictures", "videos"])));
        let any = offer(None, &["a.jpg", "b.mp4", "c.pdf", "d"]);
        assert!(any.is_taken_by(&taking(&["files"])) && !any.is_taken_by(&taking(&["pictures"])));
    }

    #[test]
    fn files_are_copied_among_an_apps_own_each_time_in_a_folder_of_theirs() {
        let root = folder("into");
        let (from, data) = (root.join("from"), root.join("chat"));
        for place in ["a", "b"] {
            fs::create_dir_all(from.join(place)).unwrap();
            fs::write(from.join(place).join("photo.jpg"), place).unwrap();
        }
        let files = [of(&from.join("a/photo.jpg")), of(&from.join("b/photo.jpg"))];
        let paths = |files: &[Offered], anew| {
            let given = share_into(&data, files, anew).unwrap();
            given.into_iter().map(|(path, _)| path).collect::<Vec<_>>()
        };
        let first = paths(&files, true);
        assert_eq!(first, ["~/shared/1/photo.jpg", "~/shared/1/photo (2).jpg"]);
        fs::write(own_folder(&data).join("shared/1/photo.jpg"), b"changed").unwrap();
        assert_eq!(fs::read(&files[0].at).unwrap(), b"a", "the one it is a copy of stays");
        assert_eq!(paths(&files[1..], false), ["~/shared/2/photo.jpg"]);
        assert_eq!(paths(&files[1..], true), ["~/shared/1/photo.jpg"]);
        assert!(!own_folder(&data).join("shared/2").exists(), "what was left there is gone");
        let gone = [files[0].clone(), of(&from.join("none.jpg"))];
        assert!(share_into(&data, &gone, false).is_err());
        assert!(!own_folder(&data).join("shared/2").exists(), "all of them, or none");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_file_goes_under_the_name_it_is_given_and_nowhere_but_its_folder() {
        let root = folder("named");
        let file = root.join("0192-id.bin");
        fs::write(&file, b"words").unwrap();
        let named = |name: &str| Offered::new(file.clone(), name.to_owned());
        let given = share_into(&root.join("chat"), &[named("List.txt"), named("../../a")], true);
        let own = |name: &str| format!("~/shared/1/{name}");
        let expected =
            [(own("List.txt"), "List.txt".to_owned()), (own("_.._a"), "../../a".to_owned())];
        assert_eq!(given.unwrap(), expected);
        assert_eq!(
            (kind_of("List.txt"), kind_of("A.JPG"), kind_of("b.mp4")),
            ("files", "pictures", "videos")
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn files_larger_than_an_app_may_hold_are_not_copied() {
        let root = folder("large");
        let large = root.join("film.mp4");
        fs::File::create(&large).unwrap().set_len((1 << 30) + 1).unwrap();
        let error = share_into(&root.join("chat"), &[of(&large)], true).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::StorageFull);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn what_an_app_is_given_it_reads_once() {
        let mut app = state(&[]);
        assert!(app.given().unwrap().is_none());
        let files = vec![("~/shared/1/a.jpg".to_owned(), "a.jpg".to_owned())];
        app.given = Some(Given { words: None, files });
        let given = app.given().unwrap().unwrap();
        assert_eq!((&*given.files[0].path, &*given.files[0].name), ("~/shared/1/a.jpg", "a.jpg"));
        assert!(app.given().unwrap().is_none());
    }
}
