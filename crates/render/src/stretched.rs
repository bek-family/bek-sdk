//! A picture stretched over a box, row by row: a sticker that moves, a
//! video, a photo in a message, each drawn anew as often as a screen is.

use std::ops::Range;

use crate::span::Span;
use crate::through::{WHOLE, lay, mixed};
use crate::{Canvas, Corners, Rect, bands};

/// Where between two of a picture's pixels one of the canvas's is: the
/// first, the one after it, and how much of that, of [`WHOLE`].
#[derive(Clone, Copy)]
struct Between {
    first: usize,
    next: usize,
    part: u32,
}

impl Between {
    /// Of the canvas's `at`th pixel, when `most` of the picture's are from
    /// `from` on, each as long as `scale` of the canvas's. Past its edges it
    /// goes on as they are.
    fn of(at: usize, (from, scale): (f32, f32), most: usize) -> Self {
        let last = most.saturating_sub(1);
        let there = ((at as f32 + 0.5 - from) / scale - 0.5).clamp(0.0, last as f32);
        let first = there as usize;
        let part = ((there - first as f32) * WHOLE as f32).round() as u32;
        Self { first, next: (first + 1).min(last), part }
    }
}

/// A picture's pixels, premultiplied, and how many are in a row.
pub struct Pixels<'a> {
    all: &'a [[u8; 4]],
    width: usize,
}

impl<'a> Pixels<'a> {
    pub fn of(rgba: &'a [u8], width: u32) -> Self {
        Self { all: rgba.as_chunks().0, width: width as usize }
    }
}

/// How a picture is put where it is stretched to: over what is there, so much
/// of it, of [`WHOLE`]; under it; or not, and what is there is cleared for it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Lay {
    Over(u32),
    Under,
    Clear,
}

impl Lay {
    /// Over it, `opacity` (0 to 1) of it.
    pub fn over(opacity: f32) -> Self {
        Self::Over((opacity.clamp(0.0, 1.0) * WHOLE as f32).round() as u32)
    }
}

impl Canvas {
    /// `picture` stretched over `rect`, put there as `how` says, within the
    /// clip: each pixel whose middle is in it.
    pub(crate) fn stretch(&mut self, picture: &Pixels<'_>, rect: Rect, how: Lay) {
        let (columns, rows) = self.pixels_in(rect.intersection(&self.clip_rect()));
        if columns.is_empty() || rows.is_empty() || how == Lay::Over(0) {
            return;
        }
        let (width, height) = (picture.width, picture.all.len() / picture.width);
        let across = (rect.x, rect.width / width as f32);
        let down = (rect.y, rect.height / height as f32);
        let places: Vec<Between> = columns.clone().map(|x| Between::of(x, across, width)).collect();
        let rounded: Vec<(Rect, Corners)> = self.rounded_clips().collect();
        let stride = self.width() as usize * 4;
        let all = &mut self.rgba_mut()[rows.start * stride..rows.end * stride];
        bands::each(all, stride, |first, band| {
            let (mut mixes, mut line) = (Vec::new(), vec![[0; 4]; columns.len()]);
            for (index, row) in band.chunks_exact_mut(stride).enumerate() {
                let y = rows.start + first + index;
                let clips: Vec<Span> =
                    rounded.iter().map(|(rect, corners)| Span::of(y, *rect, *corners)).collect();
                let seen =
                    clips.iter().fold(columns.clone(), |seen, clip| meet(&seen, &clip.touched()));
                if seen.is_empty() {
                    continue;
                }
                let own = seen.start - columns.start..seen.end - columns.start;
                let line = &mut line[own.clone()];
                if how == Lay::Clear {
                    line.fill([u8::MAX; 4]);
                } else {
                    picture.line(Between::of(y, down, height), &places[own], &mut mixes, line);
                }
                for clip in &clips {
                    fade_edges(line, seen.start, clip);
                }
                let row = &mut row.as_chunks_mut().0[seen];
                match how {
                    Lay::Over(part) => lay(row, line, part),
                    Lay::Under => lay_under(row, line),
                    Lay::Clear => clear(row, line),
                }
            }
        });
    }
}

impl Pixels<'_> {
    /// Its pixels at `places` of the row at `down`, put in `line`; `mixes` is
    /// room for that row.
    fn line(&self, down: Between, places: &[Between], mixes: &mut Vec<u32>, line: &mut [[u8; 4]]) {
        let (Some(first), Some(last)) = (places.first(), places.last()) else {
            return;
        };
        let (from, to) = (first.first, last.next + 1);
        let row = |at: usize| self.all[at * self.width + from..at * self.width + to].iter();
        mixes.clear();
        mixes.extend(row(down.first).zip(row(down.next)).map(|(one, other)| {
            mixed(u32::from_le_bytes(*one), u32::from_le_bytes(*other), down.part)
        }));
        for (pixel, place) in line.iter_mut().zip(places) {
            let (one, other) = (mixes[place.first - from], mixes[place.next - from]);
            *pixel = mixed(one, other, place.part).to_le_bytes();
        }
    }
}

/// `line` seen through what of `row` is clear.
fn lay_under(row: &mut [[u8; 4]], line: &[[u8; 4]]) {
    for (pixel, under) in row.iter_mut().zip(line) {
        let clear = u16::from(u8::MAX - pixel[3]);
        if clear > 0 {
            for (over, under) in pixel.iter_mut().zip(under) {
                *over = over.saturating_add(((u16::from(*under) * clear + 127) / 255) as u8);
            }
        }
    }
}

/// `row` cleared as much as `line` covers it.
fn clear(row: &mut [[u8; 4]], line: &[[u8; 4]]) {
    for (pixel, covers) in row.iter_mut().zip(line) {
        let left = u16::from(u8::MAX - covers[3]);
        *pixel = pixel.map(|value| ((u16::from(value) * left + 127) / 255) as u8);
    }
}

/// The pixels of a line that begins at `from` which `clip` covers in part
/// only, as much of them as it does.
fn fade_edges(line: &mut [[u8; 4]], from: usize, clip: &Span) {
    let (whole, all) = (clip.solid(), from..from + line.len());
    let edges = [from..whole.start.max(from), whole.end.max(from)..all.end];
    for x in edges.into_iter().flat_map(|edge| meet(&edge, &all)) {
        let part = (clip.covers(x) * WHOLE as f32).round() as u32;
        let pixel = &mut line[x - from];
        *pixel = mixed(0, u32::from_le_bytes(*pixel), part).to_le_bytes();
    }
}

fn meet(one: &Range<usize>, other: &Range<usize>) -> Range<usize> {
    let from = one.start.max(other.start);
    from..one.end.min(other.end).max(from)
}

#[cfg(test)]
mod tests {
    use tiny_skia::{FilterQuality, PixmapPaint, Transform};

    use super::*;
    use crate::{Bitmap, Color};

    fn picture() -> Bitmap {
        let pixel = |at: u32| [(at * 7 % 256) as u8, (at / 12 * 20) as u8, 90, 255];
        Bitmap::from_rgba(12, 12, (0..144).flat_map(pixel).collect()).unwrap()
    }

    /// The picture stretched here, and by tiny-skia, within a clip.
    fn both(place: Rect, corners: f32) -> [Canvas; 2] {
        let mut canvases = [Canvas::new(80, 80), Canvas::new(80, 80)];
        for canvas in &mut canvases {
            canvas.clear(Color::WHITE);
            canvas.push_clip(Rect::new(0.0, 10.0, 80.0, 50.0));
            if corners > 0.0 {
                canvas.push_clip_rounded(place, corners);
            }
        }
        canvases[0].draw_bitmap(&picture(), place, 0.8);
        let scale = (place.width / 12.0, place.height / 12.0);
        let onto = Transform::from_row(scale.0, 0.0, 0.0, scale.1, place.x, place.y);
        let quality = FilterQuality::Bilinear;
        let paint = PixmapPaint { opacity: 0.8, quality, ..PixmapPaint::default() };
        canvases[1].draw_pixmap(picture().pixmap(), paint, onto);
        canvases
    }

    #[test]
    fn it_is_as_a_picture_drawn_by_the_library_whole_and_within_a_clip() {
        for (place, corners) in [
            (Rect::new(4.0, 6.0, 60.0, 60.0), 0.0),
            (Rect::new(-7.25, 3.5, 70.0, 40.5), 0.0),
            (Rect::new(10.0, 12.0, 48.0, 40.0), 9.0),
        ] {
            let [ours, theirs] = both(place, corners);
            let off = ours.rgba().iter().zip(theirs.rgba()).map(|(a, b)| a.abs_diff(*b));
            // A corner is smoothed row by row here, and there by a finer grid.
            let like = if corners > 0.0 { 40 } else { 6 };
            let far = off.filter(|off| *off > like).count();
            assert!(far <= 40, "{place:?}, {corners}: {far}");
        }
    }

    #[test]
    fn nothing_of_it_is_drawn_when_it_is_wholly_clear_or_out_of_the_clip() {
        let mut canvas = Canvas::new(20, 20);
        canvas.clear(Color::BLACK);
        canvas.draw_bitmap(&picture(), canvas.bounds(), 0.0);
        canvas.draw_bitmap(&picture(), Rect::new(30.0, 0.0, 10.0, 10.0), 1.0);
        assert!(canvas.rgba().as_chunks().0.iter().all(|pixel| *pixel == [0, 0, 0, 255]));
    }
}
