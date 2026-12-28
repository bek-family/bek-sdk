//! A picture of the shared files edited for an app (`files.edited`, as its
//! `edit` says): lighter, warmer, sharper, in the look of a filter, then
//! turned, cropped and drawn on. For its view the picture is worked on
//! fitted, and kept so between calls, as a slider moves; to save it, every
//! pixel of it is, on a thread of its own, into a new file: the picture
//! edited is never written over. So is a picture made fit to be sent
//! (`files.save-fitted`): smaller, and without what a camera wrote in it of
//! where and when it was taken.

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::{DynamicImage, Rgba, RgbaImage, imageops};

use crate::bindings::bek::phone::files::{Edit, Filter, Part, Stroke};
use crate::files::picture_of;
use crate::films::{self, OpenFilm, is_film};
use crate::net::Bell;

/// The quality of a JPEG written, as the camera's photos have; and of one
/// to be sent.
const QUALITY: u8 = 92;
const SENT_QUALITY: u8 = 80;
/// The size a picture is looked at in to say what suits it.
const LOOKED_AT: u32 = 256;
/// The most lines and places of one drawn: a finger's for some minutes.
const MAX_STROKES: usize = 500;
const MAX_POINTS: usize = 20_000;

/// The picture edited, fitted for the view: its path, the size it was
/// fitted within, and its pixels; and those being written.
#[derive(Default)]
pub struct Edits {
    base: Option<(String, u32, RgbaImage)>,
    saving: Vec<(u32, Receiver<bool>)>,
    last: u32,
}

impl Edits {
    /// The picture at `file`, `path` as the app names it, as `edit` makes
    /// it, fitted within `max` pixels a side.
    pub fn view(
        &mut self,
        (path, file): (&str, &Path),
        edit: &Edit,
        max: u32,
    ) -> Option<RgbaImage> {
        let kept = self.base.as_ref().filter(|(kept, fitted, _)| kept == path && *fitted >= max);
        if kept.is_none() {
            self.base = picture_of(file, Some(max)).map(|image| (path.to_owned(), max, image));
        }
        let (_, fitted, image) = self.base.as_ref()?;
        // A smaller one, a filter's sample, is made of the one kept.
        let whole = *fitted <= max || image.width().max(image.height()) <= max;
        Some(edited(if whole { image.clone() } else { smaller(image, max) }, edit))
    }

    /// The picture at `from`, whole, written as `edit` makes it at `to`: the
    /// number that says when it is.
    pub fn save(&mut self, (from, to): (PathBuf, PathBuf), edit: Edit, bell: &Bell) -> u32 {
        self.begin(bell, move || {
            let image = picture_of(&from, None).map(|image| edited(image, &edit));
            image.is_some_and(|image| written(image, &to, QUALITY).is_ok())
        })
    }

    /// The picture at `from`, or the first frame of the video there, which
    /// `open` opens, fitted within `max` pixels a side and written at `to`
    /// to be sent: the number that says when it is.
    pub fn save_fitted(
        &mut self,
        (from, to): (PathBuf, PathBuf),
        max: u32,
        open: Option<OpenFilm>,
        bell: &Bell,
    ) -> u32 {
        self.begin(bell, move || {
            let image = if is_film(&from) {
                films::first_frame(&from, open.as_ref(), max)
            } else {
                picture_of(&from, Some(max))
            };
            image.is_some_and(|image| written(on_white(image), &to, SENT_QUALITY).is_ok())
        })
    }

    /// `write`, which writes a picture, done on a thread of its own, and
    /// `bell` rung then: its number, 0 when there is no thread for it.
    fn begin(&mut self, bell: &Bell, write: impl FnOnce() -> bool + Send + 'static) -> u32 {
        let (done, wait) = mpsc::channel();
        let rung = bell.clone();
        bell.begin();
        let spawned = thread::Builder::new().name("edited".to_owned()).spawn(move || {
            let _ = done.send(write());
            rung.ring();
        });
        if spawned.is_err() {
            bell.ring();
            return 0;
        }
        self.last += 1;
        self.saving.push((self.last, wait));
        self.last
    }

    /// Whether the picture of that number is written, once it is known.
    pub fn saved(&mut self, id: u32) -> Option<bool> {
        let at = self.saving.iter().position(|(saving, _)| *saving == id)?;
        let result = match self.saving[at].1.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => false,
        };
        self.saving.remove(at);
        Some(result)
    }
}

/// `image` as it is seen on white: a JPEG has no transparency.
fn on_white(mut image: RgbaImage) -> RgbaImage {
    for Rgba([red, green, blue, alpha]) in image.pixels_mut() {
        let there = u16::from(*alpha);
        for channel in [red, green, blue] {
            *channel = ((u16::from(*channel) * there + 255 * (255 - there)) / 255) as u8;
        }
        *alpha = 255;
    }
    image
}

/// `image` fitted within `max` pixels a side.
pub fn smaller(image: &RgbaImage, max: u32) -> RgbaImage {
    let (width, height) = image.dimensions();
    let longest = width.max(height);
    let fit = |side: u32| (side * max / longest).max(1);
    imageops::thumbnail(image, fit(width), fit(height))
}

/// An edit that changes nothing.
pub fn nothing() -> Edit {
    Edit {
        light: 0,
        contrast: 0,
        warmth: 0,
        sharpness: 0,
        filter: Filter::Plain,
        turns: 0,
        kept: Part { left: 0, top: 0, width: 1000, height: 1000 },
        strokes: Vec::new(),
    }
}

/// The light, contrast and warmth that suit the picture at `file`: its
/// darkest near black and its lightest near white, its middle neither dark
/// nor pale, and half of what colours it as a whole taken away.
pub fn suggested(file: &Path) -> Option<Edit> {
    let image = picture_of(file, Some(LOOKED_AT))?;
    let mut lumas: Vec<f32> = image.pixels().map(|pixel| luma(pixel.0.map(part))).collect();
    lumas.sort_by(f32::total_cmp);
    let at = |share: usize| lumas[(lumas.len() - 1) * share / 100];
    let (dark, middle, bright) = (at(1), at(50), at(99));
    let stretch = 1.0 / (bright - dark).clamp(0.4, 1.0);
    let contrast = ((stretch - 1.0) / STRETCH * 100.0).min(50.0);
    // Halfway to where a gamma brings the middle to it.
    let light = -(MIDDLE.ln() / middle.clamp(0.05, 0.95).ln()).log2() * 50.0;
    let sum = image.pixels().fold([0.0; 3], |sum: [f32; 3], pixel| {
        [0, 1, 2].map(|channel| sum[channel] + part(pixel.0[channel]))
    });
    let cast = (sum[2] - sum[0]) / (sum[2] + sum[0]).max(1.0);
    let warmth = cast / WARMER * 50.0;
    let whole = |value: f32, most: f32| value.clamp(-most, most).round() as i32;
    Some(Edit {
        light: whole(light, 40.0),
        contrast: whole(contrast, 50.0),
        warmth: whole(warmth, 20.0),
        ..nothing()
    })
}

/// How light the middle of a picture that suits is.
const MIDDLE: f32 = 0.46;
/// How much further from the middle the most contrast takes a level, and
/// how much of itself the most warmth gives red, and takes of blue.
const STRETCH: f32 = 0.7;
const WARMER: f32 = 0.2;

/// `image` as `edit` makes it.
fn edited(mut image: RgbaImage, edit: &Edit) -> RgbaImage {
    colour(&mut image, edit);
    if edit.sharpness != 0 {
        image = sharpened(&image, edit.sharpness.clamp(-100, 100) as f32 / 100.0);
    }
    image = match edit.turns % 4 {
        1 => imageops::rotate90(&image),
        2 => imageops::rotate180(&image),
        3 => imageops::rotate270(&image),
        _ => image,
    };
    let (left, top, width, height) = kept(&edit.kept, image.dimensions());
    if (width, height) != image.dimensions() {
        image = imageops::crop_imm(&image, left, top, width, height).to_image();
    }
    for stroke in edit.strokes.iter().take(MAX_STROKES) {
        draw(&mut image, stroke);
    }
    image
}

/// The part of a picture of `size` that is kept, in its pixels: at least
/// one.
fn kept(part: &Part, (width, height): (u32, u32)) -> (u32, u32, u32, u32) {
    let along = |from: u32, long: u32, all: u32| {
        let start = (all * from.min(1000) / 1000).min(all - 1);
        (start, (all * long.min(1000) / 1000).clamp(1, all - start))
    };
    let (left, width) = along(part.left, part.width, width);
    let (top, height) = along(part.top, part.height, height);
    (left, top, width, height)
}

/// A level of 0 to 255 as a part of 1; and back.
fn part(level: u8) -> f32 {
    f32::from(level) / 255.0
}

fn level(part: f32) -> u8 {
    (part.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn luma([red, green, blue, ..]: [f32; 4]) -> f32 {
    0.299 * red + 0.587 * green + 0.114 * blue
}

/// What a filter does: how strong the colours stay, how much further from
/// the middle a level goes, how much warmer it is, and how far black is
/// raised.
struct Look {
    saturation: f32,
    contrast: f32,
    warmth: f32,
    raised: f32,
}

impl Look {
    fn of(filter: Filter) -> Self {
        let [saturation, contrast, warmth, raised] = match filter {
            Filter::Plain => [1.0, 0.0, 0.0, 0.0],
            Filter::Vivid => [1.4, 0.12, 0.0, 0.0],
            Filter::Warm => [1.1, 0.04, 0.6, 0.02],
            Filter::Cool => [0.95, 0.06, -0.6, 0.0],
            Filter::Mono => [0.0, 0.1, 0.0, 0.0],
            Filter::Faded => [0.65, -0.1, 0.15, 0.09],
        };
        Self { saturation, contrast, warmth, raised }
    }
}

/// The light, the contrast, the warmth and the filter of `edit` given to
/// `image`: each channel's levels by a table, then their colours.
fn colour(image: &mut RgbaImage, edit: &Edit) {
    let look = Look::of(edit.filter);
    let share = |value: i32| value.clamp(-100, 100) as f32 / 100.0;
    let gamma = 2_f32.powf(-share(edit.light));
    let stretch = 1.0 + STRETCH * share(edit.contrast) + look.contrast;
    let warmth = share(edit.warmth) + look.warmth;
    let tables = [1.0 + WARMER * warmth, 1.0, 1.0 - WARMER * warmth].map(|gain| {
        std::array::from_fn::<u8, 256, _>(|at| {
            let lit = part(at as u8).powf(gamma);
            let spread = (0.5 + (lit - 0.5) * stretch) * gain;
            level(look.raised + spread * (1.0 - look.raised))
        })
    });
    // In 256ths, whole: a picture has millions of pixels.
    let strong = (look.saturation * 256.0).round() as i32;
    for pixel in image.pixels_mut() {
        let [red, green, blue, alpha] = pixel.0;
        let [red, green, blue] =
            [tables[0][red as usize], tables[1][green as usize], tables[2][blue as usize]];
        if strong == 256 {
            pixel.0 = [red, green, blue, alpha];
            continue;
        }
        let channels = [red, green, blue].map(i32::from);
        let grey = (77 * channels[0] + 150 * channels[1] + 29 * channels[2]) >> 8;
        let coloured =
            channels.map(|channel| (grey + (((channel - grey) * strong) >> 8)).clamp(0, 255) as u8);
        pixel.0 = [coloured[0], coloured[1], coloured[2], alpha];
    }
}

/// `image` sharper by `by`, its details stronger against what is about
/// them; or below 0 softer, towards that.
fn sharpened(image: &RgbaImage, by: f32) -> RgbaImage {
    // As wide on the whole picture as on the view's copy of it.
    let radius = (image.width().max(image.height()) / 1000).max(1);
    let about = blurred(&blurred(image, radius, true), radius, false);
    let strength = ((if by > 0.0 { by * 1.6 } else { by }) * 256.0).round() as i32;
    let mut sharp = image.clone();
    for (pixel, about) in sharp.pixels_mut().zip(about.pixels()) {
        for channel in 0..3 {
            let (own, near) = (i32::from(pixel.0[channel]), i32::from(about.0[channel]));
            pixel.0[channel] = (own + (((own - near) * strength) >> 8)).clamp(0, 255) as u8;
        }
    }
    sharp
}

/// `image` with each pixel the mean of those within `radius` of it, along
/// its rows (`across`) or its columns.
fn blurred(image: &RgbaImage, radius: u32, across: bool) -> RgbaImage {
    let (width, height) = image.dimensions();
    let (lines, long) = if across { (height, width) } else { (width, height) };
    let place = |line: u32, at: u32| if across { (at, line) } else { (line, at) };
    let mut out = image.clone();
    let count = 2 * radius + 1;
    for line in 0..lines {
        let read = |at: i64| {
            let at = at.clamp(0, i64::from(long) - 1) as u32;
            let (x, y) = place(line, at);
            image.get_pixel(x, y).0
        };
        let mut sum = [0_u32; 3];
        for at in -i64::from(radius)..=i64::from(radius) {
            let pixel = read(at);
            sum = [0, 1, 2].map(|channel| sum[channel] + u32::from(pixel[channel]));
        }
        for at in 0..long {
            let (x, y) = place(line, at);
            let pixel = out.get_pixel_mut(x, y);
            for (channel, sum) in pixel.0.iter_mut().zip(sum) {
                *channel = (sum / count) as u8;
            }
            let (gone, come) =
                (read(i64::from(at) - i64::from(radius)), read(i64::from(at + radius) + 1));
            sum = [0, 1, 2]
                .map(|channel| sum[channel] + u32::from(come[channel]) - u32::from(gone[channel]));
        }
    }
    out
}

/// `stroke` drawn on `image`: a round pen's line through its places.
fn draw(image: &mut RgbaImage, stroke: &Stroke) {
    let (width, height) = (image.width() as f32, image.height() as f32);
    let radius = (stroke.width.clamp(1, 1000) as f32 / 1000.0 * width / 2.0).max(0.5);
    let places: Vec<(f32, f32)> = stroke
        .points
        .iter()
        .take(MAX_POINTS)
        .map(|(x, y)| (*x as f32 / 1000.0 * width, *y as f32 / 1000.0 * height))
        .collect();
    let [_, red, green, blue] = stroke.colour.to_be_bytes();
    let ink = [red, green, blue];
    if let [only] = places.as_slice() {
        line(image, (*only, *only), radius, ink);
    }
    for pair in places.windows(2) {
        line(image, (pair[0], pair[1]), radius, ink);
    }
}

/// The pixels within `radius` of the line `from` to `to` inked, those at
/// its edge as much as they are in it.
fn line(image: &mut RgbaImage, (from, to): ((f32, f32), (f32, f32)), radius: f32, ink: [u8; 3]) {
    let (along, down) = (to.0 - from.0, to.1 - from.1);
    let square = (along * along + down * down).max(f32::EPSILON);
    let range = |one: f32, other: f32, all: u32| {
        let first = (one.min(other) - radius - 1.0).max(0.0) as u32;
        first..((one.max(other) + radius + 2.0).max(0.0) as u32).min(all)
    };
    let (columns, rows) = (range(from.0, to.0, image.width()), range(from.1, to.1, image.height()));
    for y in rows {
        for x in columns.clone() {
            let (px, py) = (x as f32 + 0.5 - from.0, y as f32 + 0.5 - from.1);
            let near = ((px * along + py * down) / square).clamp(0.0, 1.0);
            let away = (px - near * along).hypot(py - near * down);
            let cover = (radius + 0.5 - away).clamp(0.0, 1.0);
            if cover > 0.0 {
                let Rgba([red, green, blue, _]) = image.get_pixel_mut(x, y);
                for (under, over) in [red, green, blue].into_iter().zip(ink) {
                    *under = level(part(*under) * (1.0 - cover) + part(over) * cover);
                }
            }
        }
    }
}

/// `image` written as a new file at `to`, a JPEG of `quality` unless it is
/// named a PNG: beside it under a hidden name
/// first, so that a half of it is never seen; not over what came to be
/// there meanwhile.
fn written(image: RgbaImage, to: &Path, quality: u8) -> io::Result<()> {
    let name = to.file_name().map(|name| name.to_string_lossy()).unwrap_or_default();
    let part = to.with_file_name(format!(".{name}.part"));
    let result = encoded(image, &part, (!is_png(to)).then_some(quality)).and_then(|()| {
        if to.symlink_metadata().is_ok() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        fs::rename(&part, to)
    });
    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result
}

fn is_png(path: &Path) -> bool {
    path.extension().is_some_and(|end| end.eq_ignore_ascii_case("png"))
}

/// `image` written at `at`: a JPEG of the quality given, else a PNG.
fn encoded(image: RgbaImage, at: &Path, jpeg: Option<u8>) -> io::Result<()> {
    let mut out = BufWriter::new(File::create(at)?);
    let result = if let Some(quality) = jpeg {
        // A JPEG has no transparency.
        let whole = DynamicImage::ImageRgba8(image).into_rgb8();
        whole.write_with_encoder(JpegEncoder::new_with_quality(&mut out, quality))
    } else {
        image.write_with_encoder(PngEncoder::new(&mut out))
    };
    result.map_err(io::Error::other)?;
    out.flush()?;
    out.get_ref().sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture of one colour, 20 by 10.
    fn plain(colour: [u8; 3]) -> RgbaImage {
        let [red, green, blue] = colour;
        RgbaImage::from_pixel(20, 10, Rgba([red, green, blue, 255]))
    }

    fn middle(image: &RgbaImage) -> [u8; 4] {
        image.get_pixel(image.width() / 2, image.height() / 2).0
    }

    #[test]
    fn nothing_done_leaves_every_pixel() {
        let mut image = plain([12, 130, 240]);
        image.put_pixel(3, 3, Rgba([255, 0, 7, 255]));
        assert_eq!(edited(image.clone(), &nothing()), image);
    }

    #[test]
    fn light_warmth_and_contrast_each_do_their_own() {
        let grey = plain([128, 128, 128]);
        let lit = middle(&edited(grey.clone(), &Edit { light: 50, ..nothing() }));
        assert!(lit[0] > 150 && lit[0] == lit[2], "{lit:?}");
        let warm = middle(&edited(grey, &Edit { warmth: 100, ..nothing() }));
        assert!(warm[0] > 128 && warm[2] < 128, "{warm:?}");
        let dark = middle(&edited(plain([60, 60, 60]), &Edit { contrast: 60, ..nothing() }));
        assert!(dark[0] < 60, "{dark:?}");
        // Black and white stay as they are lit.
        for end in [0, 255] {
            let lit = edited(plain([end; 3]), &Edit { light: -80, ..nothing() });
            assert_eq!(middle(&lit)[0], end);
        }
    }

    #[test]
    fn a_filter_without_colours_leaves_greys() {
        let mono = Edit { filter: Filter::Mono, ..nothing() };
        let [red, green, blue, _] = middle(&edited(plain([200, 40, 90]), &mono));
        assert!(red == green && green == blue);
    }

    #[test]
    fn a_smaller_view_is_made_of_the_one_kept() {
        let path = std::env::temp_dir().join(format!("bek-edit-kept-{}.png", std::process::id()));
        RgbaImage::new(400, 200).save(&path).unwrap();
        let mut edits = Edits::default();
        let sizes = [200, 50, 200].map(|max| {
            edits.view(("a.png", &path), &nothing(), max).map(|image| image.dimensions())
        });
        fs::remove_file(&path).unwrap();
        assert_eq!(sizes, [Some((200, 100)), Some((50, 25)), Some((200, 100))]);
        assert!(edits.view(("a.png", &path), &nothing(), 100).is_some(), "not read again");
    }

    #[test]
    fn a_picture_is_turned_then_cropped() {
        let mut image = plain([0, 0, 0]);
        image.put_pixel(0, 9, Rgba([255, 0, 0, 255]));
        let turned = edited(image.clone(), &Edit { turns: 1, ..nothing() });
        assert_eq!(turned.dimensions(), (10, 20));
        assert_eq!(turned.get_pixel(0, 0).0[0], 255, "the foot's left is the top's left");
        let kept = Part { left: 0, top: 0, width: 500, height: 250 };
        let cropped = edited(image, &Edit { turns: 1, kept, ..nothing() });
        assert_eq!(cropped.dimensions(), (5, 5));
        assert_eq!(cropped.get_pixel(0, 0).0[0], 255);
        let none = Part { left: 5000, top: 1000, width: 0, height: 0 };
        let one = edited(plain([9; 3]), &Edit { kept: none, ..nothing() });
        assert_eq!(one.dimensions(), (1, 1), "never nothing");
    }

    #[test]
    fn a_line_is_drawn_where_the_finger_went() {
        let across =
            Stroke { colour: 0x00FF_0000, width: 200, points: vec![(0, 500), (1000, 500)] };
        let image = edited(plain([0; 3]), &Edit { strokes: vec![across], ..nothing() });
        assert_eq!(image.get_pixel(10, 5).0, [255, 0, 0, 255]);
        assert_eq!(image.get_pixel(10, 0).0, [0, 0, 0, 255]);
    }

    #[test]
    fn sharper_parts_an_edge_further_and_softer_nearer() {
        let mut image = plain([100; 3]);
        for y in 0..10 {
            for x in 10..20 {
                image.put_pixel(x, y, Rgba([150, 150, 150, 255]));
            }
        }
        let edge = |by| {
            let image = edited(image.clone(), &Edit { sharpness: by, ..nothing() });
            i32::from(image.get_pixel(10, 5).0[0]) - i32::from(image.get_pixel(9, 5).0[0])
        };
        assert!(edge(80) > 50 && edge(-80) < 50, "{} {}", edge(80), edge(-80));
        let far = edited(image.clone(), &Edit { sharpness: 100, ..nothing() });
        assert_eq!(far.get_pixel(2, 5).0[0], 100, "what is even stays");
    }

    #[test]
    fn a_dark_picture_is_suggested_more_light() {
        let folder = std::env::temp_dir().join(format!("bek-edit-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("dark.png");
        let dark = RgbaImage::from_fn(64, 64, |x, _| {
            let level = (x * 2) as u8;
            Rgba([level, level, level, 255])
        });
        dark.save(&path).unwrap();
        let edit = suggested(&path).unwrap();
        assert!(edit.light > 0 && edit.contrast > 0 && edit.warmth == 0, "{edit:?}");
        assert!(suggested(&folder.join("none.png")).is_none());
        fs::remove_dir_all(folder).unwrap();
    }

    /// Whether the picture numbered `id` was written, waited for.
    fn waited(edits: &mut Edits, id: u32) -> bool {
        loop {
            if let Some(saved) = edits.saved(id) {
                return saved;
            }
            thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    #[test]
    fn a_picture_to_be_sent_is_small_turned_and_says_nothing_of_itself() {
        let folder = std::env::temp_dir().join(format!("bek-fitted-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let place = |name: &str| folder.join(name);
        // Its EXIF says that it is lying, and holds a word of its own.
        let mut exif = b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0".to_vec();
        exif.extend(b"\0\0\0\0whereabouts");
        let mut jpeg = Vec::new();
        let picture = image::RgbImage::from_pixel(400, 200, image::Rgb([200, 40, 90]));
        picture.write_with_encoder(JpegEncoder::new(&mut jpeg)).unwrap();
        let mut taken = [b"\xFF\xD8\xFF\xE1", &(exif.len() as u16 + 2).to_be_bytes()[..]].concat();
        taken.extend([&exif[..], &jpeg[2..]].concat());
        fs::write(place("taken.jpg"), taken).unwrap();
        fs::write(place("film.avi"), films::tests::avi((64, 32), 5)).unwrap();
        RgbaImage::new(30, 30).save(place("clear.png")).unwrap();
        let mut edits = Edits::default();
        let mut sent = |from: &str| {
            let to = place(from).with_extension("sent.jpg");
            let id = edits.save_fitted((place(from), to.clone()), 100, None, &Bell::silent());
            waited(&mut edits, id).then(|| fs::read(&to).unwrap())
        };
        let taken = sent("taken.jpg").unwrap();
        assert!(!taken.windows(4).any(|four| four == b"Exif" || four == b"wher"));
        assert_eq!(image::load_from_memory(&taken).unwrap().into_rgb8().dimensions(), (50, 100));
        let film = image::load_from_memory(&sent("film.avi").unwrap()).unwrap().into_rgb8();
        assert_eq!(film.dimensions(), (64, 32), "none is made larger");
        let clear = image::load_from_memory(&sent("clear.png").unwrap()).unwrap().into_rgb8();
        assert!(clear.get_pixel(9, 9).0[0] > 250, "nothing is seen as white");
        assert!(sent("none.jpg").is_none());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn an_edited_picture_is_a_new_file_never_over_one() {
        let folder = std::env::temp_dir().join(format!("bek-saved-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let (from, to) = (folder.join("a.png"), folder.join("b.jpg"));
        plain([200, 40, 90]).save(&from).unwrap();
        let mut edits = Edits::default();
        let mut save = |to: &Path| {
            let (turned, bell) = (Edit { turns: 1, ..nothing() }, Bell::silent());
            let id = edits.save((from.clone(), to.to_owned()), turned, &bell);
            let saved = waited(&mut edits, id);
            assert_eq!(edits.saved(id), None, "said once");
            assert!(bell.rang());
            saved
        };
        assert!(save(&to));
        assert!(!save(&to), "it is there");
        assert!(!save(&from), "nor over the one edited");
        assert_eq!(picture_of(&to, None).unwrap().dimensions(), (10, 20));
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 2, "nothing half written stays");
        fs::remove_dir_all(folder).unwrap();
    }
}
