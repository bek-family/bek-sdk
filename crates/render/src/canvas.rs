//! What a frame is drawn on: the screen's pixels in memory, RGBA with alpha
//! premultiplied, and the clip that limits what is drawn on them.

use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};

use tiny_skia::{
    FillRule, Mask, Paint, Path, PathBuilder, Pixmap, PixmapMut, PixmapPaint, Transform,
};

use crate::bands;
use crate::shapes::Corners;
use crate::{Color, Rect};

/// A picture in memory, `width` by `height` pixels.
pub struct Canvas {
    pixmap: Pixmap,
    /// The clips in force, innermost last; each already within the one
    /// before it.
    clips: Vec<Clip>,
    /// The shadows drawn last, blurred.
    pub(crate) shadows: Vec<crate::shadow::Blurred>,
    /// What its pixels are known by ([`Canvas::stamp`]); 0 once anything
    /// is drawn.
    stamp: u64,
}

/// A box of whole pixels of a canvas.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cells {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// What may be drawn on: a box, and the rounded box it is the bounds of,
/// when its corners are rounded.
#[derive(Clone, Copy)]
struct Clip {
    rect: Rect,
    rounded: Option<(Rect, Corners)>,
}

/// Whether what is drawn may be worked out only for the rows the clip lets
/// be seen. A curve may not: tiny-skia cuts it at the edge of the rows it is
/// given and smooths what is left a little otherwise, and a part of a page
/// drawn again would not be as it was drawn whole.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Cut {
    AtClip,
    Never,
}

impl Canvas {
    /// A transparent canvas.
    ///
    /// # Panics
    ///
    /// When either side is 0.
    #[must_use]
    pub fn new(width: u32, height: u32) -> Self {
        let pixmap = Pixmap::new(width, height).expect("a canvas is at least a pixel");
        Self { pixmap, clips: Vec::new(), shadows: Vec::new(), stamp: 0 }
    }

    #[must_use]
    pub fn width(&self) -> u32 {
        self.pixmap.width()
    }

    #[must_use]
    pub fn height(&self) -> u32 {
        self.pixmap.height()
    }

    /// The whole canvas as a box.
    #[must_use]
    pub fn bounds(&self) -> Rect {
        Rect::new(0.0, 0.0, self.width() as f32, self.height() as f32)
    }

    /// The pixels, premultiplied RGBA, a row after another.
    #[must_use]
    pub fn rgba(&self) -> &[u8] {
        self.pixmap.data()
    }

    pub(crate) fn rgba_mut(&mut self) -> &mut [u8] {
        self.stamp = 0;
        self.pixmap.data_mut()
    }

    /// The canvas's `rows` written by `write`, whatever the clip: RGBA, a
    /// row after another, opaque. For a picture come from elsewhere, as wide
    /// as the canvas.
    pub fn write_rows<T>(&mut self, rows: Range<u32>, write: impl FnOnce(&mut [u8]) -> T) -> T {
        let stride = self.width() as usize * 4;
        let last = rows.end.min(self.height()) as usize;
        let first = (rows.start as usize).min(last);
        write(&mut self.rgba_mut()[first * stride..last * stride])
    }

    /// What the pixels are known by, when they were named and nothing was
    /// drawn since: two canvases' of one stamp, or one canvas's at two
    /// times, are the same. `None` for pixels nobody named.
    #[must_use]
    pub fn stamp(&self) -> Option<u64> {
        (self.stamp != 0).then_some(self.stamp)
    }

    /// The pixels named as they are now, as no others are: their stamp.
    pub fn name(&mut self) -> u64 {
        static NAMED: AtomicU64 = AtomicU64::new(0);
        self.stamp = NAMED.fetch_add(1, Ordering::Relaxed) + 1;
        self.stamp
    }

    /// What is in `area` moved by whole pixels, (`dx`, `dy`), what leaves
    /// it lost: a page scrolled. What it leaves bare is as it was, to be
    /// drawn.
    pub fn shift(&mut self, area: Rect, (dx, dy): (i32, i32)) {
        let (columns, rows) = self.pixels_in(area);
        let width = self.width() as usize * 4;
        let (wide, high) = (columns.len() as i32, rows.len() as i32);
        if dx.abs() >= wide || dy.abs() >= high {
            return;
        }
        let first = columns.start + dx.min(0).unsigned_abs() as usize;
        let taken = first * 4..(first + (wide - dx.abs()) as usize) * 4;
        let put = (first as i32 + dx) as usize * 4;
        let stride = width;
        let data = self.rgba_mut();
        let mut row = |from: usize| {
            let to = (from as i32 + dy) as usize * stride + put;
            data.copy_within(from * stride + taken.start..from * stride + taken.end, to);
        };
        let (top, bottom) = (rows.start as i32, rows.end as i32);
        let from = (top - dy.min(0)) as usize..(bottom - dy.max(0)) as usize;
        // From the end it moves to, so that none is written over before it
        // is read.
        if dy > 0 { from.rev().for_each(&mut row) } else { from.for_each(&mut row) }
    }

    /// Every pixel the color, whatever the clip.
    pub fn clear(&mut self, color: Color) {
        self.stamp = 0;
        self.pixmap.fill(color.to_skia());
    }

    /// Every pixel of `place` the color, whatever the clip.
    ///
    /// # Panics
    ///
    /// When `place` is not on the canvas.
    pub fn wipe(&mut self, place: Cells, color: Color) {
        let stride = self.width() as usize * 4;
        let rows = place.y as usize * stride..(place.y + place.height) as usize * stride;
        let columns = place.x as usize..(place.x + place.width) as usize;
        let color = color.to_skia().premultiply().to_color_u8();
        let pixel = [color.red(), color.green(), color.blue(), color.alpha()];
        bands::each(&mut self.rgba_mut()[rows], stride, |_, rows| {
            for row in rows.chunks_exact_mut(stride) {
                row.as_chunks_mut().0[columns.clone()].fill(pixel);
            }
        });
    }

    /// Its pixels traded for others, as many: what it is known by stays, for
    /// who keeps them ([`Roll::take_all`](crate::Roll::take_all)).
    pub(crate) fn trade(&mut self, pixels: &mut Vec<u8>) {
        let size = tiny_skia::IntSize::from_wh(self.width(), self.height());
        let other = size.and_then(|size| Pixmap::from_vec(std::mem::take(pixels), size));
        if let Some(other) = other {
            *pixels = std::mem::replace(&mut self.pixmap, other).take();
        }
    }

    /// Another canvas of the same size copied over this one, whatever the
    /// clip.
    ///
    /// # Panics
    ///
    /// When the sizes differ.
    pub fn copy_from(&mut self, other: &Self) {
        assert_eq!(
            (self.width(), self.height()),
            (other.width(), other.height()),
            "a canvas is copied from one of its size",
        );
        let stride = self.width() as usize * 4;
        let source = other.rgba();
        bands::each(self.rgba_mut(), stride, |first, rows| {
            rows.copy_from_slice(&source[first * stride..][..rows.len()]);
        });
        self.stamp = other.stamp;
    }

    /// The pixels of `place` as `other`, a canvas of the same size, has
    /// them.
    ///
    /// # Panics
    ///
    /// When the sizes differ, or `place` is not on them.
    pub fn take(&mut self, other: &Self, place: Cells) {
        assert_eq!((self.width(), self.height()), (other.width(), other.height()));
        let stride = self.width() as usize * 4;
        let rows = place.y as usize * stride..(place.y + place.height) as usize * stride;
        let columns = place.x as usize * 4..(place.x + place.width) as usize * 4;
        let source = &other.rgba()[rows.clone()];
        bands::each(&mut self.rgba_mut()[rows], stride, |first, rows| {
            let source = source[first * stride..].chunks_exact(stride);
            for (row, source) in rows.chunks_exact_mut(stride).zip(source) {
                row[columns.clone()].copy_from_slice(&source[columns.clone()]);
            }
        });
    }

    /// Every pixel set to the color `shade` gives for its place, for a
    /// picture worked out pixel by pixel, as the wallpaper is.
    pub fn shade_each(&mut self, shade: impl Fn(u32, u32) -> Color) {
        let width = self.width();
        let pixels = self.rgba_mut().as_chunks_mut::<4>().0;
        for (index, pixel) in pixels.iter_mut().enumerate() {
            let index = index as u32;
            let color = shade(index % width, index / width);
            let alpha = u16::from(color.alpha);
            let premultiplied = |channel: u8| ((u16::from(channel) * alpha + 127) / 255) as u8;
            *pixel = [
                premultiplied(color.red),
                premultiplied(color.green),
                premultiplied(color.blue),
                color.alpha,
            ];
        }
    }

    /// The color of the pixel at (`x`, `y`), alpha premultiplied; `None`
    /// outside the canvas.
    #[must_use]
    pub fn pixel(&self, x: u32, y: u32) -> Option<Color> {
        if x >= self.width() || y >= self.height() {
            return None;
        }
        let pixel = self.pixmap.pixel(x, y)?;
        Some(Color {
            red: pixel.red(),
            green: pixel.green(),
            blue: pixel.blue(),
            alpha: pixel.alpha(),
        })
    }

    /// Limits what is drawn next to `rect`, within the clip already in
    /// force, until the matching [`Canvas::pop_clip`].
    pub fn push_clip(&mut self, rect: Rect) {
        self.clips.push(Clip { rect: rect.intersection(&self.clip_rect()), rounded: None });
    }

    /// Drawing limited to `rect` with its corners rounded, within the clip
    /// in force, its rounded edge smoothed: a picture in a rounded box.
    /// Until the matching [`Canvas::pop_clip`].
    pub fn push_clip_rounded(&mut self, rect: Rect, corners: impl Into<Corners>) {
        let rounded = Some((rect, corners.into()));
        self.clips.push(Clip { rect: rect.intersection(&self.clip_rect()), rounded });
    }

    /// Ends the innermost clip.
    pub fn pop_clip(&mut self) {
        self.clips.pop();
    }

    /// Where drawing is allowed now: the innermost clip, else the canvas.
    #[must_use]
    pub fn clip_rect(&self) -> Rect {
        self.clips.last().map_or_else(|| self.bounds(), |clip| clip.rect)
    }

    /// The part of the canvas inside `rect`, to whole pixels, as a canvas of
    /// its own; `None` when `rect` is not within it.
    #[must_use]
    pub fn cropped(&self, rect: Rect) -> Option<Canvas> {
        let (x, y) = (rect.x.round() as i32, rect.y.round() as i32);
        let (width, height) = (rect.width.round() as u32, rect.height.round() as u32);
        let area = tiny_skia::IntRect::from_xywh(x, y, width, height)?;
        // tiny-skia cuts out what of `rect` is on the canvas; a part sticking
        // out is refused instead, so that a part is always the size asked.
        let inside = area.right() <= self.pixmap.width() as i32
            && area.bottom() <= self.pixmap.height() as i32
            && x >= 0
            && y >= 0;
        inside.then(|| self.pixmap.clone_rect(area)).flatten().map(|pixmap| Self {
            pixmap,
            clips: Vec::new(),
            shadows: Vec::new(),
            stamp: 0,
        })
    }

    /// Its pixels, for another canvas to draw.
    pub(crate) fn pixmap(&self) -> &Pixmap {
        &self.pixmap
    }

    /// The rounded boxes the clip is within, beside being a box.
    pub(crate) fn rounded_clips(&self) -> impl Iterator<Item = (Rect, Corners)> {
        self.clips.iter().filter_map(|clip| clip.rounded)
    }

    /// Whether the clip leaves out more than a box's outside.
    pub(crate) fn clip_is_rounded(&self) -> bool {
        self.rounded_clips().next().is_some()
    }

    /// The whole rows of `rect` filled with an opaque color, within a clip
    /// that is a box: each pixel between its sides set, the ones its sides
    /// cross as much as they are covered, in quarters, as tiny-skia
    /// smooths them.
    pub(crate) fn fill_rows(&mut self, rect: Rect, color: Color) {
        let (columns, rows) = self.pixels_in(self.clip_rect());
        let rows = rows.start.max(rect.y as usize)..rows.end.min(rect.bottom().max(0.0) as usize);
        let most = self.width() as f32 * 4.0;
        let quarters = |edge: f32| (edge * 4.0).round().clamp(0.0, most) as usize;
        let (left, right) = (quarters(rect.x), quarters(rect.right()));
        let whole = left.div_ceil(4).max(columns.start)..(right / 4).min(columns.end);
        // The pixels its sides cross, and the quarters of each it covers.
        let sides = [(left / 4, (4 - left % 4) % 4), (right / 4, right % 4)];
        let pixel = [color.red, color.green, color.blue, 255];
        let stride = self.width() as usize * 4;
        for row in self.rgba_mut().chunks_exact_mut(stride).take(rows.end).skip(rows.start) {
            let row = row.as_chunks_mut::<4>().0;
            if !whole.is_empty() {
                row[whole.clone()].fill(pixel);
            }
            for (at, covered) in sides {
                if covered > 0 && columns.contains(&at) {
                    over_quarters(&mut row[at], pixel, covered);
                }
            }
        }
    }

    /// A path filled with a paint, within the clip.
    pub(crate) fn fill_path(&mut self, path: &Path, paint: &Paint<'_>, rule: FillRule) {
        let bounds = path.bounds();
        let bounds = Rect::new(bounds.x(), bounds.y(), bounds.width(), bounds.height());
        self.fill_path_in(path, paint, rule, (bounds, self.rows_of(bounds)));
    }

    /// The part of a path in the rows `rows` filled with a paint, within the
    /// clip; `bounds` is how far it reaches.
    pub(crate) fn fill_path_in(
        &mut self,
        path: &Path,
        paint: &Paint<'_>,
        rule: FillRule,
        (bounds, rows): (Rect, Range<usize>),
    ) {
        self.within_clip(bounds, (rows, Cut::Never), |pixels, moved, mask| {
            pixels.fill_path(path, paint, rule, moved, mask);
        });
    }

    /// A picture drawn through `transform`, within the clip.
    pub(crate) fn draw_pixmap(
        &mut self,
        pixmap: &Pixmap,
        paint: PixmapPaint,
        transform: Transform,
    ) {
        let size = (pixmap.width() as f32, pixmap.height() as f32);
        let Some(bounds) = tiny_skia::Rect::from_xywh(0.0, 0.0, size.0, size.1)
            .and_then(|whole| whole.transform(transform))
        else {
            return;
        };
        let bounds = Rect::new(bounds.x(), bounds.y(), bounds.width(), bounds.height());
        let rows = self.rows_of(bounds);
        self.within_clip(bounds, (rows, Cut::AtClip), |pixels, moved, mask| {
            pixels.draw_pixmap(0, 0, pixmap.as_ref(), &paint, transform.post_concat(moved), mask);
        });
    }

    /// The canvas's rows that what is within `bounds` may change: one more on
    /// each side, for what is smoothed at the edges.
    fn rows_of(&self, bounds: Rect) -> Range<usize> {
        let row = |at: f32| (at.max(0.0) as usize).min(self.height() as usize);
        row(bounds.y.floor() - 1.0)..row(bounds.bottom().ceil() + 1.0)
    }

    /// `draw` given the canvas's rows `rows`, how far up it they are, and the
    /// clip as a mask of them when its corners are rounded; what a straight
    /// one leaves out is put back as it was after: tiny-skia blends what it
    /// is given a mask for a little otherwise. Nothing is drawn when the clip
    /// leaves nothing of `bounds`.
    fn within_clip(
        &mut self,
        bounds: Rect,
        (rows, cut): (Range<usize>, Cut),
        draw: impl FnOnce(&mut PixmapMut<'_>, Transform, Option<&Mask>),
    ) {
        let (columns, clip) = self.pixels_in(self.clip_rect());
        let seen = rows.start.max(clip.start)..rows.end.min(clip.end);
        let beside = bounds.x >= columns.end as f32 || bounds.right() <= columns.start as f32;
        if seen.is_empty() || columns.is_empty() || beside {
            return;
        }
        let rows = if cut == Cut::AtClip { seen.clone() } else { rows };
        let (top, bottom) = (rows.start, rows.end);
        let moved = Transform::from_translate(0.0, -(top as f32));
        let mask = self
            .clip_is_rounded()
            .then(|| self.mask(columns.clone(), bottom - top, moved))
            .flatten();
        let width = self.width();
        let stride = width as usize * 4;
        // How far it may reach beside the clip, in a row's bytes.
        let reach = |at: f32| (at.max(0.0) as usize).min(width as usize) * 4;
        let left = reach(bounds.x.floor() - 1.0)..columns.start * 4;
        let right = columns.end * 4..reach(bounds.right().ceil() + 1.0);
        let data = &mut self.rgba_mut()[top * stride..bottom * stride];
        let (above, below) = ((seen.start - top) * stride, (seen.end - top) * stride);
        let outside: Vec<Range<usize>> = [0..above, below..data.len()]
            .into_iter()
            .chain(
                (above..below)
                    .step_by(stride)
                    .flat_map(|row| [&left, &right].map(|side| row + side.start..row + side.end)),
            )
            .filter(|bytes| !bytes.is_empty())
            .collect();
        let left_out: Vec<u8> =
            outside.iter().flat_map(|bytes| &data[bytes.clone()]).copied().collect();
        if let Some(mut pixels) = PixmapMut::from_bytes(data, width, (bottom - top) as u32) {
            draw(&mut pixels, moved, mask.as_ref());
        }
        let mut left_out = left_out.as_slice();
        for bytes in outside {
            let (these, rest) = left_out.split_at(bytes.len());
            data[bytes].copy_from_slice(these);
            left_out = rest;
        }
    }

    /// The clips in force as a mask `height` rows high, the canvas `moved`
    /// up to them: `columns` of them, less what rounded corners leave out.
    fn mask(&self, columns: Range<usize>, height: usize, moved: Transform) -> Option<Mask> {
        let mut mask = Mask::new(self.width(), height as u32)?;
        for row in mask.data_mut().chunks_exact_mut(self.width() as usize) {
            row[columns.clone()].fill(255);
        }
        for (rect, corners) in self.rounded_clips() {
            let mut builder = PathBuilder::new();
            crate::shapes::push_rounded_rect(&mut builder, rect, corners);
            if let Some(path) = builder.finish() {
                mask.intersect_path(&path, FillRule::Winding, true, moved);
            }
        }
        Some(mask)
    }

    /// The pixels whose middles are in `rect`: those a clip to it lets be
    /// drawn.
    #[must_use]
    pub fn cells(&self, rect: Rect) -> Cells {
        let (columns, rows) = self.pixels_in(rect);
        let (x, y) = (columns.start as u32, rows.start as u32);
        Cells { x, y, width: columns.len() as u32, height: rows.len() as u32 }
    }

    /// The columns and the rows of the pixels whose middles are in `rect`.
    pub(crate) fn pixels_in(&self, rect: Rect) -> (Range<usize>, Range<usize>) {
        let span = |from: f32, to: f32, most: u32| {
            let at = |edge: f32| (edge - 0.5).ceil().clamp(0.0, most as f32) as usize;
            at(from)..at(to).max(at(from))
        };
        let rows = span(rect.y, rect.bottom(), self.height());
        (span(rect.x, rect.right(), self.width()), rows)
    }
}

/// An opaque color over a pixel it covers `quarters` quarters of.
fn over_quarters(under: &mut [u8; 4], color: [u8; 4], quarters: usize) {
    let covered = quarters as u32 * 64;
    for (under, over) in under.iter_mut().zip(color) {
        let mixed = u32::from(over) * covered + u32::from(*under) * (256 - covered);
        *under = ((mixed + 128) >> 8) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rounded_clip_leaves_its_corners_out() {
        let mut canvas = Canvas::new(40, 40);
        canvas.clear(Color::WHITE);
        canvas.push_clip_rounded(Rect::new(0.0, 0.0, 40.0, 40.0), 12.0);
        canvas.fill(Rect::new(0.0, 0.0, 40.0, 40.0), 0.0, Color::BLACK);
        canvas.pop_clip();
        assert_eq!(canvas.pixel(0, 0), Some(Color::WHITE), "the corner is outside");
        assert_eq!(canvas.pixel(20, 20), Some(Color::BLACK));
        assert_eq!(canvas.pixel(0, 20), Some(Color::BLACK), "an edge's middle is inside");
    }

    #[test]
    fn pixels_move_within_their_area_and_no_others() {
        let mut canvas = Canvas::new(4, 4);
        canvas.shade_each(|x, y| Color::rgb(x * 16 + y));
        let area = Rect::new(1.0, 1.0, 3.0, 3.0);
        canvas.shift(area, (0, -1));
        assert_eq!(canvas.pixel(2, 1), Some(Color::rgb(2 * 16 + 2)), "from the row under it");
        assert_eq!(canvas.pixel(2, 0), Some(Color::rgb(2 * 16)), "outside, as it was");
        assert_eq!(canvas.pixel(0, 1), Some(Color::rgb(1)), "outside, as it was");
        canvas.shift(area, (0, 1));
        assert_eq!(canvas.pixel(2, 2), Some(Color::rgb(2 * 16 + 2)), "back again");
        canvas.shift(area, (1, 0));
        assert_eq!(canvas.pixel(3, 2), Some(Color::rgb(2 * 16 + 2)));
        assert_eq!(canvas.pixel(0, 2), Some(Color::rgb(2)), "outside, as it was");
    }

    #[test]
    fn a_box_filled_by_rows_is_as_one_smoothed_whole() {
        for rect in [
            Rect::new(3.0, 2.0, 30.0, 34.0),
            Rect::new(3.25, 2.5, 30.5, 33.75),
            Rect::new(-4.0, -3.5, 60.0, 60.0),
        ] {
            let (mut by_rows, mut smoothed) = (Canvas::new(40, 40), Canvas::new(40, 40));
            for canvas in [&mut by_rows, &mut smoothed] {
                canvas.clear(Color::WHITE);
                canvas.push_clip(Rect::new(1.0, 1.0, 37.0, 37.0));
            }
            by_rows.fill(rect, 6.0, Color::rgb(0x20_40_80));
            let mut builder = PathBuilder::new();
            crate::shapes::push_rounded_rect(&mut builder, rect, Corners::all(6.0));
            let mut paint = Paint { anti_alias: true, ..Paint::default() };
            paint.set_color(Color::rgb(0x20_40_80).to_skia());
            smoothed.fill_path(&builder.finish().unwrap(), &paint, FillRule::Winding);
            let off = by_rows.rgba().iter().zip(smoothed.rgba()).map(|(a, b)| a.abs_diff(*b)).max();
            assert!(off <= Some(2), "{rect:?}: {off:?}");
        }
    }

    #[test]
    fn a_stamp_is_of_the_pixels_until_anything_is_drawn() {
        let mut canvas = Canvas::new(2, 2);
        assert_eq!(canvas.stamp(), None);
        let named = canvas.name();
        assert_eq!(canvas.stamp(), Some(named));
        canvas.fill(canvas.bounds(), 0.0, Color::WHITE);
        assert_eq!(canvas.stamp(), None);
        assert_ne!(canvas.name(), named);
    }

    #[test]
    fn each_pixel_is_shaded_by_its_place() {
        let mut canvas = Canvas::new(3, 2);
        canvas.shade_each(|x, y| if x == 2 && y == 1 { Color::WHITE } else { Color::BLACK });
        assert_eq!(canvas.pixel(2, 1), Some(Color::WHITE));
        assert_eq!(canvas.pixel(0, 0), Some(Color::BLACK));
        assert_eq!(canvas.pixel(3, 0), None);
    }

    #[test]
    fn a_clip_keeps_drawing_inside_it_and_ends_when_popped() {
        let mut canvas = Canvas::new(20, 20);
        canvas.clear(Color::BLACK);
        canvas.push_clip(Rect::new(0.0, 0.0, 10.0, 20.0));
        canvas.fill(canvas.bounds(), 0.0, Color::WHITE);
        assert_eq!(canvas.pixel(5, 5), Some(Color::WHITE));
        assert_eq!(canvas.pixel(15, 5), Some(Color::BLACK));
        canvas.pop_clip();
        canvas.fill(canvas.bounds(), 0.0, Color::WHITE);
        assert_eq!(canvas.pixel(15, 5), Some(Color::WHITE));
    }

    #[test]
    fn a_clip_inside_a_clip_is_their_meeting() {
        let mut canvas = Canvas::new(20, 20);
        canvas.push_clip(Rect::new(0.0, 0.0, 10.0, 10.0));
        canvas.push_clip(Rect::new(5.0, 5.0, 10.0, 10.0));
        assert_eq!(canvas.clip_rect(), Rect::new(5.0, 5.0, 5.0, 5.0));
    }
}
