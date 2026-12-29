//! A picture laid over a canvas moved, larger or smaller, or turned, and
//! faded: what a page moves is drawn once and laid anew each frame, all of a
//! screen in the time one has.

use std::ops::Range;

use tiny_skia::{FilterQuality, PixmapPaint, Transform};

use crate::{Canvas, Cells, Rect, bands};

/// What a place between two pixels, and how much of a picture is seen, are
/// counted in, as shifts.
const PLACE: u32 = 16;
const PART: u32 = 8;
pub(crate) const WHOLE: u32 = 1 << PART;
/// Two of a pixel's four bytes, each with room over it.
const PAIR: u32 = 0x00FF_00FF;
/// How unlike a whole number of pixels a move may be, and be one.
const SAME: f32 = 0.001;

/// A picture to be laid over a canvas, transparent where it has nothing:
/// where `matrix` takes it, `opacity` (0 to 1) of it, within a box.
#[derive(Clone, Copy)]
pub struct Laid<'a> {
    pub picture: &'a Canvas,
    pub matrix: [f32; 6],
    pub opacity: f32,
    pub within: Rect,
}

/// A canvas for others to be laid over again and again: a row of it that is
/// of one colour, as most of a page's ground is, is not read again.
pub struct Ground {
    canvas: Canvas,
    plain: Vec<Option<[u8; 4]>>,
}

impl Ground {
    #[must_use]
    pub fn new(canvas: Canvas) -> Self {
        let one = |row: &[u8]| {
            let (first, rest) = row.as_chunks::<4>().0.split_first()?;
            rest.iter().all(|pixel| pixel == first).then_some(*first)
        };
        let plain = canvas.rgba().chunks_exact(canvas.width() as usize * 4).map(one).collect();
        Self { canvas, plain }
    }

    /// The `columns` of its row `y` put in a canvas's.
    fn put(&self, row: &mut [u8], y: usize, columns: Range<usize>) {
        let to = &mut row[columns.start * 4..columns.end * 4];
        if let Some(pixel) = self.plain[y] {
            to.as_chunks_mut().0.fill(pixel);
        } else {
            let from = y * self.canvas.width() as usize * 4;
            to.copy_from_slice(&self.canvas.rgba()[from + columns.start * 4..][..to.len()]);
        }
    }
}

impl Canvas {
    /// `picture`, transparent where it has nothing, laid over this canvas
    /// where `matrix` takes it, `opacity` (0 to 1) of it, within the clip.
    /// The matrix, `[xx, yx, xy, yy, dx, dy]`, takes a point `(x, y)` of the
    /// picture's to `(xx x + xy y + dx, yx x + yy y + dy)` of this canvas's;
    /// when it takes the picture to a line, nothing is drawn.
    pub fn lay_through(&mut self, picture: &Canvas, matrix: [f32; 6], opacity: f32) {
        if self.clip_is_rounded() {
            let [xx, yx, xy, yy, dx, dy] = matrix;
            let quality = FilterQuality::Bilinear;
            let paint = PixmapPaint { opacity: opacity.clamp(0.0, 1.0), quality, ..<_>::default() };
            self.draw_pixmap(picture.pixmap(), paint, Transform::from_row(xx, yx, xy, yy, dx, dy));
            return;
        }
        self.lay_all(None, &[Laid { picture, matrix, opacity, within: self.clip_rect() }]);
    }

    /// Pictures laid over this canvas, each over those before it; and under
    /// them first what `under`, a canvas as large, has in its place. All of
    /// it is done to a row before the next: a processor waits for its memory
    /// more than it works, and has a row at hand.
    ///
    /// # Panics
    ///
    /// When the canvases' sizes differ, or the place is not on them.
    pub fn lay_all(&mut self, under: Option<(&Ground, Cells)>, laid: &[Laid<'_>]) {
        let overs: Vec<Over<'_>> = laid.iter().filter_map(|laid| self.over(laid)).collect();
        let under = under.map(|(ground, place)| {
            let size = (ground.canvas.width(), ground.canvas.height());
            assert_eq!(size, (self.width(), self.height()));
            let columns = place.x as usize..(place.x + place.width) as usize;
            (ground, columns, place.y as usize..(place.y + place.height) as usize)
        });
        let rows = overs.iter().map(|over| &over.rows).chain(under.iter().map(|under| &under.2));
        let Some(rows) =
            rows.cloned().reduce(|one, other| one.start.min(other.start)..one.end.max(other.end))
        else {
            return;
        };
        let stride = self.width() as usize * 4;
        let all = &mut self.rgba_mut()[rows.start * stride..rows.end * stride];
        bands::each(all, stride, |first, band| {
            for (index, row) in band.chunks_exact_mut(stride).enumerate() {
                let y = rows.start + first + index;
                if let Some((ground, columns, rows)) = &under
                    && rows.contains(&y)
                {
                    ground.put(row, y, columns.clone());
                }
                let row = row.as_chunks_mut().0;
                overs
                    .iter()
                    .filter(|over| over.rows.contains(&y))
                    .for_each(|over| over.lay(row, y));
            }
        });
    }

    /// How a picture is laid over this canvas; none when nothing of it is
    /// seen there.
    fn over<'a>(&self, laid: &Laid<'a>) -> Option<Over<'a>> {
        let Laid { picture, matrix, opacity, within } = *laid;
        let part = (opacity.clamp(0.0, 1.0) * WHOLE as f32).round() as u32;
        let back = undone(matrix).filter(|_| part > 0)?;
        let (columns, rows) = self.pixels_in(within);
        let rows = reached(matrix, picture, &rows);
        let (moved, size) = (whole_move(matrix), size(picture));
        let picture = picture.rgba().as_chunks().0;
        let over = Over { picture, size, back, part, moved, columns, rows };
        (!over.columns.is_empty() && !over.rows.is_empty()).then_some(over)
    }
}

fn size(canvas: &Canvas) -> (usize, usize) {
    (canvas.width() as usize, canvas.height() as usize)
}

/// The way back of a matrix, if there is one.
fn undone([xx, yx, xy, yy, dx, dy]: [f32; 6]) -> Option<[f32; 6]> {
    let area = xx * yy - yx * xy;
    let [bxx, byx, bxy, byy] = [yy / area, -yx / area, -xy / area, xx / area];
    let back = [bxx, byx, bxy, byy, -(bxx * dx + bxy * dy), -(byx * dx + byy * dy)];
    (area.is_normal() && back.iter().all(|number| number.is_finite())).then_some(back)
}

/// By how many whole pixels it moves, when that is all it does.
fn whole_move([xx, yx, xy, yy, dx, dy]: [f32; 6]) -> Option<(i64, i64)> {
    let near = |is: f32, to: f32| (is - to).abs() < SAME;
    let only = near(xx, 1.0) && near(yx, 0.0) && near(xy, 0.0) && near(yy, 1.0);
    let whole = near(dx, dx.round()) && near(dy, dy.round());
    (only && whole).then(|| (dx.round() as i64, dy.round() as i64))
}

/// Those of `rows` that it may reach.
fn reached(matrix: [f32; 6], picture: &Canvas, rows: &Range<usize>) -> Range<usize> {
    let [_, yx, _, yy, _, dy] = matrix;
    let (across, down) = (picture.width() as f32, picture.height() as f32);
    let ends = [0.0, yx * across, yy * down, yx * across + yy * down].map(|y| y + dy);
    let least = ends.iter().fold(f32::MAX, |least, y| least.min(*y));
    let most = ends.iter().fold(f32::MIN, |most, y| most.max(*y));
    let from = rows.start.max((least.floor() - 1.0).max(0.0) as usize);
    from..rows.end.min((most.ceil() + 1.0).max(0.0) as usize).max(from)
}

/// A picture as it is laid over a canvas.
struct Over<'a> {
    picture: &'a [[u8; 4]],
    size: (usize, usize),
    /// From the canvas's places to the picture's.
    back: [f32; 6],
    /// How much of it is seen, of [`WHOLE`].
    part: u32,
    /// By how many whole pixels it is moved, when that is all.
    moved: Option<(i64, i64)>,
    /// Where on the canvas it may be.
    columns: Range<usize>,
    rows: Range<usize>,
}

impl Over<'_> {
    /// Over the canvas's row `y`.
    fn lay(&self, row: &mut [[u8; 4]], y: usize) {
        let at = (self.columns.start, y);
        let row = &mut row[self.columns.clone()];
        match self.moved {
            Some(by) => self.lay_moved(row, at, by),
            None => self.lay_row(row, at),
        }
    }

    /// Over a row of the canvas from `(x, y)` on, moved by whole pixels.
    fn lay_moved(&self, row: &mut [[u8; 4]], (x, y): (usize, usize), by: (i64, i64)) {
        let (width, height) = (self.size.0 as i64, self.size.1 as i64);
        let from_y = y as i64 - by.1;
        if !(0..height).contains(&from_y) {
            return;
        }
        // Where the picture's row begins in this one.
        let start = by.0 - x as i64;
        let first = start.clamp(0, row.len() as i64);
        let last = (start + width).clamp(first, row.len() as i64);
        if first >= last {
            return;
        }
        let taken = (from_y * width + first - start) as usize;
        let pixels = &self.picture[taken..taken + (last - first) as usize];
        lay(&mut row[first as usize..last as usize], pixels, self.part);
    }

    /// Over a row of the canvas from `(x, y)` on, each pixel of it worked out
    /// between the four of the picture's it is nearest to.
    fn lay_row(&self, row: &mut [[u8; 4]], (x, y): (usize, usize)) {
        let [xx, yx, xy, yy, dx, dy] = self.back;
        let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
        let from = (xx * x + xy * y + dx - 0.5, yx * x + yy * y + dy - 0.5);
        let within = |from: f32, step: f32, size: usize| seen(from, step, size as f32, row.len());
        let (across, down) = (within(from.0, xx, self.size.0), within(from.1, yx, self.size.1));
        let columns = across.start.max(down.start)..across.end.min(down.end);
        let fixed = |at: f32| (f64::from(at) * f64::from(1 << PLACE)) as i64;
        let step = (fixed(xx), fixed(yx));
        let at = |from: f32, step: i64| fixed(from) + step * columns.start as i64;
        let mut at = (at(from.0, step.0), at(from.1, step.1));
        for under in row.get_mut(columns).unwrap_or_default() {
            put(under, self.between(at), self.part);
            at = (at.0 + step.0, at.1 + step.1);
        }
    }

    /// What is at a place between its pixels; past its edges, nothing.
    #[inline]
    fn between(&self, at: (i64, i64)) -> u32 {
        let (x, y) = (at.0 >> PLACE, at.1 >> PLACE);
        let past = |at: i64| (at >> (PLACE - PART)) as u32 & (WHOLE - 1);
        let (right, down) = (past(at.0), past(at.1));
        let (width, height) = (self.size.0 as i64, self.size.1 as i64);
        let inside = x >= 0 && y >= 0 && x + 1 < width && y + 1 < height;
        let [over, under] = if inside {
            let first = (y * width + x) as usize;
            [first, first + self.size.0].map(|at| {
                let two = &self.picture[at..at + 2];
                [u32::from_le_bytes(two[0]), u32::from_le_bytes(two[1])]
            })
        } else {
            let one = |x: i64, y: i64| {
                let there = (0..width).contains(&x) && (0..height).contains(&y);
                if there { u32::from_le_bytes(self.picture[(y * width + x) as usize]) } else { 0 }
            };
            [[one(x, y), one(x + 1, y)], [one(x, y + 1), one(x + 1, y + 1)]]
        };
        if over == under && over[0] == over[1] {
            return over[0];
        }
        mixed(mixed(over[0], over[1], right), mixed(under[0], under[1], right), down)
    }
}

/// The places of a row of `most` pixels at which `from + step * place` is
/// nearer to a line of `size` pixels than a whole one.
fn seen(from: f32, step: f32, size: f32, most: usize) -> Range<usize> {
    let (first, last) = if step.abs() < f32::EPSILON {
        let there = from > -1.0 && from < size;
        (0.0, if there { most as f32 } else { 0.0 })
    } else {
        let (one, other) = ((-1.0 - from) / step, (size - from) / step);
        (one.min(other).ceil(), one.max(other).floor() + 1.0)
    };
    let first = first.clamp(0.0, most as f32) as usize;
    first..(last.clamp(0.0, most as f32) as usize).max(first)
}

/// `part` (of [`WHOLE`]) of `other`, and the rest of `one`, their four bytes
/// two at a time.
#[inline]
pub(crate) fn mixed(one: u32, other: u32, part: u32) -> u32 {
    let half = |shift: u32| {
        let (one, other) = ((one >> shift) & PAIR, (other >> shift) & PAIR);
        ((one * (WHOLE - part) + other * part) >> PART) & PAIR
    };
    half(0) | half(8) << 8
}

/// `part` of a premultiplied pixel over another: rounded once, so that a
/// colour over the same colour is that colour, however much of it is seen. A
/// ground that lost a shade as it faded would be seen to jump as that ends.
#[inline]
fn put(under: &mut [u8; 4], over: u32, part: u32) {
    const HALF: u32 = 0x0080_0080;
    // How much of the pixel is covered, of `WHOLE`, to the nearest: the sums
    // below then stay within their two bytes.
    let covered = (over >> 24) * part + 127;
    let left = WHOLE - ((covered + 1 + (covered >> 8)) >> 8);
    let was = u32::from_le_bytes(*under);
    let half = |shift: u32| {
        let (over, was) = ((over >> shift) & PAIR, (was >> shift) & PAIR);
        ((over * part + was * left + HALF) >> PART) & PAIR
    };
    *under = (half(0) | half(8) << 8).to_le_bytes();
}

/// `part` of premultiplied pixels over others, one over one: a few at a
/// time, as most of a picture's are all opaque or all clear, and the rest is
/// worked out alike for each, which a processor does at once.
pub(crate) fn lay(under: &mut [[u8; 4]], over: &[[u8; 4]], part: u32) {
    const FEW: usize = 16;
    let (unders, under) = under.as_chunks_mut::<FEW>();
    let (overs, over) = over.as_chunks::<FEW>();
    for (under, over) in unders.iter_mut().zip(overs) {
        let pixels = over.map(u32::from_le_bytes);
        let any = pixels.iter().fold(0, |any, pixel| any | pixel);
        let all = pixels.iter().fold(u32::MAX, |all, pixel| all & pixel);
        if part == WHOLE && all >> 24 == 255 {
            *under = *over;
        } else if any != 0 {
            under.iter_mut().zip(pixels).for_each(|(under, over)| put(under, over, part));
        }
    }
    let rest = under.iter_mut().zip(over);
    rest.for_each(|(under, over)| put(under, u32::from_le_bytes(*over), part));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, Rect};

    #[test]
    fn a_colour_over_itself_is_that_colour_however_much_of_it_is_seen() {
        for shade in 0..=255 {
            for part in 0..=WHOLE {
                let mut under = [shade, 255 - shade, shade / 2, 255];
                let over = u32::from_le_bytes(under);
                put(&mut under, over, part);
                assert_eq!(under, [shade, 255 - shade, shade / 2, 255], "{part}");
            }
        }
    }

    #[test]
    fn a_pixel_partly_clear_is_mixed_as_it_is_and_never_past_white() {
        for alpha in 0..=255u8 {
            for part in [0, 1, 77, 128, 255, 256] {
                for was in [0, 1, 128, 254, 255] {
                    let mut under = [was, was, was, 255];
                    put(&mut under, u32::from_le_bytes([alpha, alpha / 2, 0, alpha]), part);
                    let covered = f64::from(alpha) * f64::from(part) / 256.0;
                    let left = f64::from(was) * (1.0 - covered / 255.0);
                    let half = f64::from(alpha / 2) * f64::from(part) / 256.0;
                    let right = [covered + left, half + left, left, 255.0];
                    for (is, right) in under.into_iter().zip(right) {
                        assert!((f64::from(is) - right).abs() <= 1.1, "{alpha} {part} {was}");
                    }
                }
            }
        }
    }

    const STILL: [f32; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

    fn plain(width: u32, height: u32, color: Color) -> Canvas {
        let mut canvas = Canvas::new(width, height);
        canvas.clear(color);
        canvas
    }

    /// A round button in the middle of a clear picture.
    fn button() -> Canvas {
        let mut picture = Canvas::new(40, 40);
        picture.fill(Rect::new(5.0, 5.0, 30.0, 30.0), 15.0, Color::rgb(0x20_80_E0));
        picture
    }

    fn red(canvas: &Canvas, x: u32, y: u32) -> u8 {
        canvas.pixel(x, y).unwrap().red
    }

    #[test]
    fn a_picture_moved_by_whole_pixels_is_as_one_laid_there() {
        for by in [(0, 0), (7, -9), (-12, 33), (90, 0)] {
            let (mut through, mut laid) =
                (plain(60, 50, Color::WHITE), plain(60, 50, Color::WHITE));
            let matrix = [1.0, 0.0, 0.0, 1.0, by.0 as f32, by.1 as f32];
            through.lay_through(&button(), matrix, 1.0);
            laid.lay(&button(), by);
            let off = through.rgba().iter().zip(laid.rgba()).map(|(a, b)| a.abs_diff(*b)).max();
            assert!(off <= Some(1), "{by:?}: {off:?}");
        }
    }

    #[test]
    fn half_of_it_is_half_as_much_and_none_is_none() {
        let mut canvas = plain(40, 40, Color::WHITE);
        canvas.lay_through(&plain(40, 40, Color::BLACK), STILL, 0.5);
        assert!(red(&canvas, 20, 20).abs_diff(128) <= 1, "{}", red(&canvas, 20, 20));
        canvas.lay_through(&plain(40, 40, Color::BLACK), STILL, 0.0);
        assert!(red(&canvas, 20, 20).abs_diff(128) <= 1);
    }

    #[test]
    fn it_is_drawn_larger_and_turned_about_where_the_matrix_says() {
        let mut picture = Canvas::new(20, 20);
        picture.fill(Rect::new(0.0, 0.0, 10.0, 20.0), 0.0, Color::BLACK);
        let mut canvas = plain(60, 60, Color::WHITE);
        canvas.lay_through(&picture, [2.0, 0.0, 0.0, 2.0, 10.0, 10.0], 1.0);
        assert_eq!((red(&canvas, 12, 12), red(&canvas, 27, 47)), (0, 0));
        assert_eq!((red(&canvas, 32, 30), red(&canvas, 8, 30)), (255, 255));
        // A quarter to the right: what was at the left is at the top.
        let mut canvas = plain(60, 60, Color::WHITE);
        canvas.lay_through(&picture, [0.0, 1.0, -1.0, 0.0, 40.0, 10.0], 1.0);
        assert_eq!((red(&canvas, 30, 15), red(&canvas, 30, 25)), (0, 255));
        assert_eq!((red(&canvas, 21, 12), red(&canvas, 39, 12)), (0, 0));
        assert_eq!((red(&canvas, 18, 12), red(&canvas, 42, 12)), (255, 255));
    }

    #[test]
    fn nothing_is_drawn_out_of_the_clip_or_of_a_picture_with_no_width() {
        for matrix in [STILL, [1.1, 0.2, -0.2, 1.1, 0.0, 0.0]] {
            let mut canvas = plain(40, 40, Color::WHITE);
            canvas.push_clip(Rect::new(10.0, 10.0, 10.0, 10.0));
            canvas.lay_through(&plain(40, 40, Color::BLACK), matrix, 1.0);
            let black = canvas.rgba().chunks(4).filter(|pixel| pixel[0] == 0).count();
            assert_eq!(black, 100, "{matrix:?}");
            canvas.lay_through(&button(), [0.0, 0.0, 0.0, 1.0, 5.0, 0.0], 1.0);
        }
        let mut canvas = plain(40, 40, Color::WHITE);
        canvas.push_clip_rounded(canvas.bounds(), 20.0);
        canvas.lay_through(&plain(40, 40, Color::BLACK), STILL, 1.0);
        assert_eq!((red(&canvas, 0, 0), red(&canvas, 20, 20)), (255, 0));
    }

    #[test]
    fn half_a_pixel_aside_a_line_is_on_two_pixels_half_on_each() {
        let mut picture = Canvas::new(10, 10);
        picture.fill(Rect::new(4.0, 0.0, 1.0, 10.0), 0.0, Color::BLACK);
        let mut canvas = plain(20, 10, Color::WHITE);
        canvas.lay_through(&picture, [1.0, 0.0, 0.0, 1.0, 3.5, 0.0], 1.0);
        let row: Vec<u8> = (6..10).map(|x| red(&canvas, x, 5)).collect();
        assert!(row[0] == 255 && row[3] == 255, "{row:?}");
        assert!(row[1].abs_diff(128) <= 1 && row[2].abs_diff(128) <= 1, "{row:?}");
    }
}
