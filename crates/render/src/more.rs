//! The letters and pictures the built-in typefaces have not: emoji, the
//! world's other scripts, mathematics' letters. Their fonts are large, so
//! they are in a folder that is read only as a text first needs them.

use std::path::PathBuf;

use cosmic_text::fontdb::{FaceInfo, Weight};
use cosmic_text::{Buffer, FontSystem};

use crate::{Canvas, Fonts};

/// The families looked in after the built-in ones, in this order; what none
/// of them has is looked for in the others of the folder.
pub(crate) const BEHIND: [&str; 4] =
    ["Inter", "Noto Color Emoji", "Noto Sans Symbols", "Noto Sans Math"];

/// The weights a text is written in: a letter is looked for in its own only.
const WEIGHTS: [Weight; 4] = [Weight::NORMAL, Weight::MEDIUM, Weight::SEMIBOLD, Weight::BOLD];

impl Fonts {
    /// The fonts in `folder` behind the built-in ones, read as a text first
    /// has a letter those have not. The folder need not be there yet.
    pub fn more_in(&mut self, folder: impl Into<PathBuf>) {
        self.more = Some(folder.into());
    }

    /// What `shape` makes of a text: anew with the folder's fonts, if it
    /// has a letter none so far has.
    pub(crate) fn with_more(&mut self, shape: impl Fn(&mut FontSystem) -> Buffer) -> Buffer {
        let buffer = shape(&mut self.system);
        if lacks_letters(&buffer) && self.read_more() { shape(&mut self.system) } else { buffer }
    }

    /// The folder's fonts read, each for every weight; whether any was.
    fn read_more(&mut self) -> bool {
        let Some(folder) = self.more.take_if(|folder| folder.is_dir()) else {
            return false;
        };
        let database = self.system.db_mut();
        let known = database.len();
        database.load_fonts_dir(folder);
        let faces: Vec<FaceInfo> = database.faces().skip(known).cloned().collect();
        for face in &faces {
            for weight in WEIGHTS.into_iter().filter(|weight| *weight != face.weight) {
                database.push_face_info(FaceInfo { weight, ..face.clone() });
            }
        }
        !faces.is_empty()
    }
}

/// Whether a letter of a text laid out is in none of the fonts.
fn lacks_letters(buffer: &Buffer) -> bool {
    buffer.layout_runs().any(|run| run.glyphs.iter().any(|glyph| glyph.glyph_id == 0))
}

/// A glyph that is a picture, `width` by `height`, its pixels' red, green,
/// blue and alpha a row after another.
pub(crate) struct Picture<'a> {
    pub data: &'a [u8],
    pub width: u32,
    pub height: u32,
}

/// Lays `picture` over `canvas` with its top-left corner at (`left`, `top`),
/// `alpha` of 255 of it. What falls outside the canvas's clip is left out.
pub(crate) fn blend_picture(
    canvas: &mut Canvas,
    picture: &Picture<'_>,
    (left, top): (i32, i32),
    alpha: u8,
) {
    let stride = canvas.width() as usize * 4;
    let (clip_x, clip_y) = canvas.pixels_in(canvas.clip_rect());
    let (width, height) = (picture.width as i32, picture.height as i32);
    let columns = left.max(clip_x.start as i32)..(left + width).min(clip_x.end as i32);
    let rows = top.max(clip_y.start as i32)..(top + height).min(clip_y.end as i32);
    if columns.is_empty() || rows.is_empty() {
        return;
    }
    let pixels = canvas.rgba_mut();
    for y in rows {
        let from = ((y - top) * width + columns.start - left) as usize * 4;
        let (source, _) = picture.data[from..][..columns.len() * 4].as_chunks::<4>();
        let line = &mut pixels[y as usize * stride..][..stride];
        let line = &mut line[columns.start as usize * 4..columns.end as usize * 4];
        let (line, _) = line.as_chunks_mut::<4>();
        for (pixel, source) in line.iter_mut().zip(source) {
            over(pixel, *source, alpha);
        }
    }
}

/// A picture's pixel, `alpha` of it, over a premultiplied one.
fn over(pixel: &mut [u8; 4], [red, green, blue, own]: [u8; 4], alpha: u8) {
    let alpha = u32::from(own) * u32::from(alpha) / 255;
    let keep = 255 - alpha;
    for (channel, value) in pixel.iter_mut().zip([red, green, blue, 255]) {
        *channel = ((u32::from(value) * alpha + u32::from(*channel) * keep) / 255) as u8;
    }
}
