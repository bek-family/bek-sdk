//! What another app shares with the app (`share`): what `--share` or a test
//! names, or, by the page's button, something invented of what the app's
//! manifest takes; put among the app's own files as the phone puts it. And
//! what the app itself shares, said: the preview has no other app to take
//! it.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use apphost::{App, Given, Manifest, Offer, Offered};
use image::{Rgb, RgbImage};

/// The words shared when none are named, and the picture's name and size.
const WORDS: &str = "Look at this: https://example.com/samarkand";
const PICTURE: &str = "Sunset.jpg";
const SIZE: (u32, u32) = (960, 640);
/// The name of a file that is neither a picture nor a video.
const FILE: &str = "Notes.txt";

/// What `values` name, each a file of `folder` (or of anywhere, by its whole
/// path), or else words.
pub fn named(values: &[String], folder: &Path) -> Offer {
    let place = |value: &String| Some(folder.join(value)).filter(|path| path.is_file());
    let files = values.iter().filter_map(place).map(whole).collect();
    let words: Vec<&str> =
        values.iter().filter(|value| place(value).is_none()).map(String::as_str).collect();
    Offer { words: (!words.is_empty()).then(|| words.join("\n")), files }
}

/// The file at `path`, called as it is there.
fn whole(path: PathBuf) -> Offered {
    Offered::new(path, String::new())
}

/// Something invented that the app of `manifest` takes: a picture, or a file
/// with words in it, made in `folder`, and words beside it; or words alone.
///
/// # Errors
///
/// When it takes nothing, or no file can be made.
pub fn invented(manifest: &Manifest, folder: &Path) -> Result<Offer, String> {
    let words = manifest.takes("words").then(|| WORDS.to_owned());
    let file = if manifest.takes("pictures") {
        Some(picture(folder))
    } else if manifest.takes("files") {
        let at = folder.join(FILE);
        Some(fs::write(&at, WORDS).map(|()| at))
    } else {
        None
    };
    let file = file.transpose().map_err(|error| error.to_string())?;
    let files = file.into_iter().map(whole).collect();
    let offer = Offer { words, files };
    if offer == Offer::default() {
        return Err("its manifest takes none of what is invented (takes)".to_owned());
    }
    Ok(offer)
}

/// A sunset, made in `folder`: the sky's colours down to the ground's.
fn picture(folder: &Path) -> io::Result<PathBuf> {
    let at = folder.join(PICTURE);
    let (sky, ground) = ([0xFF_u32, 0xB3, 0x6B], [0x3A_u32, 0x2C, 0x5A]);
    let sunset = RgbImage::from_fn(SIZE.0, SIZE.1, |_, y| {
        let mix = |part: usize| (sky[part] * (SIZE.1 - y) + ground[part] * y) / SIZE.1;
        Rgb([0, 1, 2].map(|part| u8::try_from(mix(part)).unwrap_or(u8::MAX)))
    });
    sunset.save(&at).map_err(io::Error::other)?;
    Ok(at)
}

/// `offer` given to `app`, whose manifest is `manifest` and whose store is in
/// `data`, as the phone does; `anew` as it starts. What came of it, said.
pub fn give(
    app: &mut App,
    offer: &Offer,
    (manifest, data): (&Manifest, &Path),
    anew: bool,
) -> String {
    if !offer.is_taken_by(manifest) {
        return format!("{}: its manifest does not take it (takes)", said(offer));
    }
    // One with no files leaves alone those of before.
    let copied = if offer.files.is_empty() {
        Ok(Vec::new())
    } else {
        apphost::share_into(data, &offer.files, anew)
    };
    match copied {
        Ok(files) => {
            app.give_shared(Given { words: offer.words.clone(), files });
            format!("another app shared {}", said(offer))
        }
        Err(error) => format!("{} could not be shared: {error}", said(offer)),
    }
}

/// What `offer` holds: its words, and its files' names.
pub fn said(offer: &Offer) -> String {
    let words = offer.words.iter().map(|words| format!("{words:?}"));
    let names = offer.files.iter().map(|file| file.name.clone());
    words.chain(names).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("bek-sharing-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn taking(takes: &[&str]) -> Manifest {
        let mut manifest = Manifest::named("chat", "1");
        manifest.takes = takes.iter().map(|&kind| kind.to_owned()).collect();
        manifest
    }

    #[test]
    fn what_names_a_file_is_one_and_all_else_is_words() {
        let folder = folder("named");
        fs::write(folder.join("a.pdf"), b"a").unwrap();
        let offer = named(&["Look".to_owned(), "a.pdf".to_owned(), "b.pdf".to_owned()], &folder);
        assert_eq!(offer.files, [whole(folder.join("a.pdf"))]);
        assert_eq!(said(&offer), "\"Look\\nb.pdf\", a.pdf");
        assert_eq!(named(&[], &folder), Offer::default());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn what_is_invented_is_what_the_app_takes() {
        let folder = folder("invented");
        for takes in [&["words"][..], &["pictures"], &["files"], &["words", "files"]] {
            let manifest = taking(takes);
            assert!(invented(&manifest, &folder).unwrap().is_taken_by(&manifest), "{takes:?}");
        }
        let picture = invented(&taking(&["pictures"]), &folder).unwrap();
        assert_eq!(image::image_dimensions(&picture.files[0].at).unwrap(), SIZE);
        assert!(invented(&taking(&[]), &folder).is_err());
        assert!(invented(&taking(&["videos"]), &folder).is_err(), "none is made here");
        fs::remove_dir_all(folder).unwrap();
    }
}
