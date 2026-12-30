//! The small copy a camera keeps of a photo in the photo's own file, beside
//! what its EXIF says of it (its thumbnail, IFD1): a gallery's squares are
//! made of it, hundreds at once, where the photo itself takes a moment to
//! open. Nothing else of the EXIF is read here.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use image::{DynamicImage, ImageFormat};

/// How much of a file is read for it: an EXIF is no longer than 64 KiB, and
/// is among the first things in a JPEG.
const HEAD: u64 = 80 << 10;
/// Where a JPEG's part is that holds its EXIF, and what that begins with.
const APP1: u8 = 0xE1;
const EXIF: &[u8] = b"Exif\0\0";
/// The tags that say where the small copy begins and how long it is.
const COPY_AT: u16 = 0x0201;
const COPY_LENGTH: u16 = 0x0202;
/// How unlike the photo's shape its copy's may be, of its longer side: one of
/// another shape is of the photo before it was cut.
const UNLIKE: f32 = 0.02;

/// The small copy in the photo at `path`, which is `width` by `height` as it
/// lies, if it has one no smaller than `max` a side, or than the photo.
pub fn of(path: &Path, (width, height): (u32, u32), max: u32) -> Option<DynamicImage> {
    let mut head = Vec::new();
    File::open(path).ok()?.take(HEAD).read_to_end(&mut head).ok()?;
    let copy = copy_in(exif_in(&head)?)?;
    let copy = image::load_from_memory_with_format(copy, ImageFormat::Jpeg).ok()?;
    let (across, down) = (copy.width() as f32, copy.height() as f32);
    let shape = (width as f32 / across) / (height as f32 / down);
    let enough = copy.width().max(copy.height()) >= max.min(width.max(height));
    (enough && (shape - 1.0).abs() <= UNLIKE).then_some(copy)
}

/// The EXIF of the JPEG that begins with `head`: a TIFF.
fn exif_in(head: &[u8]) -> Option<&[u8]> {
    let mut rest = head.strip_prefix(&[0xFF, 0xD8])?;
    loop {
        let (&[0xFF, kind, high, low], after) = rest.split_first_chunk()? else {
            return None;
        };
        let length = usize::from(u16::from_be_bytes([high, low])).checked_sub(2)?;
        let part = after.get(..length)?;
        if let Some(tiff) = part.strip_prefix(EXIF).filter(|_| kind == APP1) {
            return Some(tiff);
        }
        rest = &after[length..];
    }
}

/// The copy in `tiff`, which its second folder says.
fn copy_in(tiff: &[u8]) -> Option<&[u8]> {
    let little = tiff.starts_with(b"II");
    let number = |at: usize, long: usize| -> Option<usize> {
        let bytes = tiff.get(at..at.checked_add(long)?)?;
        let add = |sum: usize, byte: &u8| sum << 8 | usize::from(*byte);
        Some(if little { bytes.iter().rev().fold(0, add) } else { bytes.iter().fold(0, add) })
    };
    let first = number(4, 4)?;
    let second = number(first + 2 + 12 * number(first, 2)?, 4).filter(|at| *at != 0)?;
    let said = |tag: u16| {
        let entries = (0..number(second, 2)?).map(|entry| second + 2 + 12 * entry);
        let mut ours = entries.filter(|at| number(*at, 2) == Some(tag.into()));
        number(ours.next()? + 8, 4)
    };
    let at = said(COPY_AT)?;
    tiff.get(at..at.checked_add(said(COPY_LENGTH)?)?)
}

#[cfg(test)]
pub mod tests {
    use std::fs;
    use std::path::PathBuf;

    use image::RgbImage;
    use image::codecs::jpeg::JpegEncoder;

    use super::*;

    fn jpeg(size: (u32, u32), grey: u8) -> Vec<u8> {
        let mut jpeg = Vec::new();
        let picture = RgbImage::from_pixel(size.0, size.1, image::Rgb([grey; 3]));
        picture.write_with_encoder(JpegEncoder::new(&mut jpeg)).unwrap();
        jpeg
    }

    /// A photo of `size`, light grey, with a dark copy of `small` in it.
    pub fn photo(name: &str, size: (u32, u32), small: (u32, u32)) -> PathBuf {
        let copy = jpeg(small, 40);
        let mut exif = b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x01\0\0\0".to_vec();
        exif.extend(26_u32.to_le_bytes());
        exif.extend(2_u16.to_le_bytes());
        for (tag, said) in [(COPY_AT, 56), (COPY_LENGTH, copy.len() as u32)] {
            exif.extend(tag.to_le_bytes());
            exif.extend(4_u16.to_le_bytes());
            exif.extend(1_u32.to_le_bytes());
            exif.extend(said.to_le_bytes());
        }
        exif.extend([0; 4]);
        exif.extend(copy);
        let mut file = vec![0xFF, 0xD8, 0xFF, APP1];
        file.extend((exif.len() as u16 + 2).to_be_bytes());
        file.extend(exif);
        file.extend(&jpeg(size, 200)[2..]);
        let path = std::env::temp_dir().join(format!("bek-{name}-{}.jpg", std::process::id()));
        fs::write(&path, file).unwrap();
        path
    }

    #[test]
    fn a_photo_has_its_small_copy_when_that_is_large_enough_and_of_its_shape() {
        let size = (800, 600);
        let path = photo("copy", size, (320, 240));
        let copy = of(&path, size, 256).expect("it has one");
        assert_eq!((copy.width(), copy.height()), (320, 240));
        assert!(of(&path, size, 512).is_none(), "it is too small");
        assert!(of(&path, (600, 600), 256).is_none(), "the photo was cut since");
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_file_cut_short_or_of_anything_else_has_none() {
        let path = photo("cut", (800, 600), (320, 240));
        let whole = fs::read(&path).unwrap();
        for length in [0, 1, 3, 5, 11, 20, 40, 60, 80, 400] {
            fs::write(&path, &whole[..length]).unwrap();
            assert!(of(&path, (800, 600), 100).is_none(), "{length}");
        }
        // Lengths and places that lead out of the file.
        for at in 2..90 {
            let mut wrong = whole.clone();
            wrong[at] = 0xFF;
            fs::write(&path, wrong).unwrap();
            let _ = of(&path, (800, 600), 100);
        }
        fs::remove_file(&path).unwrap();
    }
}
