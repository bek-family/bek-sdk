//! What moves over a whole screen, frame by frame, each in well under the
//! time the screen gives one: a layer worked out once and laid over it, a
//! part of it put back as it was, and an ink over what a finger holds.

use std::ops::Range;

use crate::span::Span;
use crate::{Canvas, Color, Corners, Rect, bands};

/// How many pixels are looked at together: all opaque, or all clear, they
/// are copied, or passed.
const TOGETHER: usize = 16;

impl Canvas {
    /// `layer`, transparent where it has nothing, laid over this canvas, its
    /// top-left at `at`. Whatever the clip.
    pub fn lay(&mut self, layer: &Canvas, at: (i32, i32)) {
        self.with_each_row(layer, at, lay_row);
    }

    /// `under` with `glass` over it, `amount` of it (0 to 1), and over both
    /// `layer`, as wide, `down` rows from the top (up, when negative): all
    /// of them opaque but the layer. In one go, a row at a time: each is as
    /// large as the screen, and going over the screen again for each costs
    /// more than what is done with it. Whatever the clip.
    ///
    /// # Panics
    ///
    /// When the sizes differ.
    pub fn lay_glass(
        &mut self,
        (under, glass): (&Canvas, &Canvas),
        amount: f32,
        (layer, down): (&Canvas, i32),
    ) {
        let size = (self.width(), self.height());
        assert!([under, glass].iter().all(|other| (other.width(), other.height()) == size));
        assert_eq!(layer.width(), size.0);
        let (under, glass, over) = (under.rgba(), glass.rgba(), layer.rgba());
        let stride = size.0 as usize * 4;
        bands::each(self.rgba_mut(), stride, |first, rows| {
            for (index, row) in rows.chunks_exact_mut(stride).enumerate() {
                let y = first + index;
                let at = y * stride;
                blend_row(row, &under[at..at + stride], &glass[at..at + stride], amount);
                let y = y as i64 - i64::from(down);
                if (0..i64::from(layer.height())).contains(&y) {
                    lay_row(row, &over[y as usize * stride..][..stride]);
                }
            }
        });
    }

    /// The canvas's `rows` as `under`, as large, has them, with `layers` over
    /// them, one after another, each transparent where it has nothing, its
    /// top-left where it says. In one go, a row at a time, as `lay_glass`:
    /// many small ones, each on its own, would each wake the other cores.
    /// Whatever the clip.
    ///
    /// # Panics
    ///
    /// When `under` is of another size.
    pub fn lay_over(&mut self, under: &Canvas, rows: Range<u32>, layers: &[(&Canvas, (i32, i32))]) {
        let size = (self.width(), self.height());
        assert_eq!(size, (under.width(), under.height()));
        let last = rows.end.min(size.1) as usize;
        let (first, stride) = ((rows.start as usize).min(last), size.0 as usize * 4);
        let layers = layers.iter().filter_map(|(layer, at)| Over::new(layer, *at, size));
        let (layers, under) = (layers.collect::<Vec<_>>(), under.rgba());
        bands::each(&mut self.rgba_mut()[first * stride..last * stride], stride, |at, band| {
            for (index, row) in band.chunks_exact_mut(stride).enumerate() {
                let y = first + at + index;
                row.copy_from_slice(&under[y * stride..][..stride]);
                for (bytes, over) in layers.iter().filter_map(|layer| layer.row(y)) {
                    lay_row(&mut row[bytes], over);
                }
            }
        });
    }

    /// `picture` put in this canvas as it is, its top-left at `at`.
    /// Whatever the clip.
    pub fn paste(&mut self, picture: &Canvas, at: (i32, i32)) {
        self.with_each_row(picture, at, <[u8]>::copy_from_slice);
    }

    /// `ink`, whatever its own alpha, over whole `rows` of an opaque canvas, on
    /// each as much of it (0 to 1) as `amount` says of that row: what is on a
    /// film's or a call's picture is read over it, frame by frame, and a
    /// gradient's fill takes a frame's time. Whatever the clip.
    pub fn veil(&mut self, ink: Color, rows: Range<u32>, amount: impl Fn(u32) -> f32 + Sync) {
        let stride = self.width() as usize * 4;
        let last = rows.end.min(self.height()) as usize;
        let first = (rows.start as usize).min(last);
        let ink = premultiplied(ink.with_alpha(255)).map(u16::from);
        bands::each(&mut self.rgba_mut()[first * stride..last * stride], stride, |at, band| {
            for (index, row) in band.chunks_exact_mut(stride).enumerate() {
                let amount = amount((first + at + index) as u32).clamp(0.0, 1.0);
                let part = (amount * 256.0).round() as u16;
                if part > 0 {
                    let (left, over) = (256 - part, ink.map(|ink| ink * part));
                    for pixel in row.as_chunks_mut::<4>().0 {
                        *pixel = std::array::from_fn(|c| {
                            ((u16::from(pixel[c]) * left + over[c]) >> 8) as u8
                        });
                    }
                }
            }
        });
    }

    /// `ink` over what is in all of `boxes`, each with its corners, and in
    /// the clip's box: a finger's ripple, within what it is on.
    pub fn ink(&mut self, ink: Color, boxes: &[(Rect, Corners)]) {
        let all = boxes.iter().fold(self.clip_rect(), |all, (rect, _)| all.intersection(rect));
        if all.is_empty() || ink.alpha == 0 {
            return;
        }
        let (width, height) = (self.width() as usize, self.height() as usize);
        let rows = all.y.max(0.0) as usize..(all.bottom().ceil() as usize).min(height);
        let (first, stride) = (rows.start, width * 4);
        let clip = (self.clip_rect(), Corners::default());
        bands::each(
            &mut self.rgba_mut()[rows.start * stride..rows.end * stride],
            stride,
            |at, band| {
                for (index, row) in band.chunks_exact_mut(stride).enumerate() {
                    let y = first + at + index;
                    let spans = boxes
                        .iter()
                        .chain([&clip])
                        .map(|(rect, corners)| Span::of(y, *rect, *corners));
                    let spans: Vec<Span> = spans.collect();
                    let touched = within(spans.iter().map(Span::touched), width);
                    let solid = within(spans.iter().map(Span::solid), width);
                    let solid = if solid.is_empty() { touched.start..touched.start } else { solid };
                    let row = row.as_chunks_mut::<4>().0;
                    for x in (touched.start..solid.start).chain(solid.end..touched.end) {
                        let covered: f32 = spans.iter().map(|span| span.covers(x)).product();
                        let alpha = (f32::from(ink.alpha) * covered).round() as u8;
                        put(&mut row[x], premultiplied(ink.with_alpha(alpha)));
                    }
                    let over = premultiplied(ink);
                    row[solid].iter_mut().for_each(|under| put(under, over));
                }
            },
        );
    }

    /// `work` given each row of this canvas that `other`, its top-left at
    /// `at`, is over, and what of `other` is over it.
    fn with_each_row(
        &mut self,
        other: &Canvas,
        at: (i32, i32),
        work: impl Fn(&mut [u8], &[u8]) + Sync,
    ) {
        let Some(over) = Over::new(other, at, (self.width(), self.height())) else {
            return;
        };
        let (rows, stride) = (over.rows.clone(), self.width() as usize * 4);
        let all = &mut self.rgba_mut()[rows.start * stride..rows.end * stride];
        bands::each(all, stride, |first, band| {
            for (index, row) in band.chunks_exact_mut(stride).enumerate() {
                if let Some((bytes, over)) = over.row(rows.start + first + index) {
                    work(&mut row[bytes], over);
                }
            }
        });
    }
}

/// A canvas over another: where the two meet.
struct Over<'a> {
    pixels: &'a [u8],
    stride: usize,
    /// Where its top is, and the rows and a row's bytes of the one under it
    /// that it is over; and the first byte of its own rows over them.
    top: i32,
    rows: Range<usize>,
    bytes: Range<usize>,
    taken: usize,
}

impl<'a> Over<'a> {
    /// `other`, its top-left at `(x, y)`, over a canvas of `width` and
    /// `height`; none beside it.
    fn new(other: &'a Canvas, (x, y): (i32, i32), (width, height): (u32, u32)) -> Option<Self> {
        let meet = |from: i32, count: u32, all: u32| {
            let end = (from + count as i32).clamp(0, all as i32);
            from.clamp(0, end) as usize..end as usize
        };
        let (columns, rows) = (meet(x, other.width(), width), meet(y, other.height(), height));
        (!columns.is_empty() && !rows.is_empty()).then(|| Self {
            pixels: other.rgba(),
            stride: other.width() as usize * 4,
            top: y,
            rows,
            bytes: columns.start * 4..columns.end * 4,
            taken: (columns.start as i32 - x) as usize * 4,
        })
    }

    /// What of it is over the row `y`, and over which of its bytes, if it is.
    fn row(&self, y: usize) -> Option<(Range<usize>, &'a [u8])> {
        self.rows.contains(&y).then(|| {
            let from = (y as i32 - self.top) as usize * self.stride + self.taken;
            (self.bytes.clone(), &self.pixels[from..][..self.bytes.len()])
        })
    }
}

/// A row of a layer over a row.
fn lay_row(under: &mut [u8], over: &[u8]) {
    let (under, over) = (under.as_chunks_mut::<4>().0, over.as_chunks::<4>().0);
    for (under, over) in under.chunks_mut(TOGETHER).zip(over.chunks(TOGETHER)) {
        let all = over.iter().fold(255, |all, pixel| all & pixel[3]);
        let any = over.iter().fold(0, |any, pixel| any | pixel[3]);
        match (any, all) {
            (0, _) => {}
            (_, 255) => under.copy_from_slice(over),
            _ => under.iter_mut().zip(over).for_each(|(under, over)| put(under, *over)),
        }
    }
}

/// A row that is `one`, and `amount` (0 to 1) of `other`.
fn blend_row(row: &mut [u8], one: &[u8], other: &[u8], amount: f32) {
    let part = (amount.clamp(0.0, 1.0) * 256.0).round() as u16;
    match part {
        0 => row.copy_from_slice(one),
        256 => row.copy_from_slice(other),
        _ => {
            for (mixed, (one, other)) in row.iter_mut().zip(one.iter().zip(other)) {
                let sum = u16::from(*one) * (256 - part) + u16::from(*other) * part;
                *mixed = (sum >> 8) as u8;
            }
        }
    }
}

/// What is in all of `ranges`, of a row `width` pixels wide.
fn within(ranges: impl Iterator<Item = Range<usize>>, width: usize) -> Range<usize> {
    let all = ranges.fold(0..width, |all, one| all.start.max(one.start)..all.end.min(one.end));
    if all.is_empty() { 0..0 } else { all }
}

/// A premultiplied pixel over another.
#[inline]
fn put(under: &mut [u8; 4], over: [u8; 4]) {
    let through = 255 - u16::from(over[3]);
    for (under, over) in under.iter_mut().zip(over) {
        let left = (u16::from(*under) * through + 127) / 255;
        *under = over.saturating_add(left as u8);
    }
}

/// A color as the canvas has it.
fn premultiplied(color: Color) -> [u8; 4] {
    let part = |channel: u8| ((u16::from(channel) * u16::from(color.alpha) + 127) / 255) as u8;
    [part(color.red), part(color.green), part(color.blue), color.alpha]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(width: u32, height: u32, color: Color) -> Canvas {
        let mut canvas = Canvas::new(width, height);
        canvas.clear(color);
        canvas
    }

    #[test]
    fn a_layer_covers_where_it_has_something_wherever_it_is_laid() {
        let mut layer = Canvas::new(8, 8);
        layer.fill(Rect::new(2.0, 0.0, 4.0, 4.0), 0.0, Color::argb(0x80_FF_FF_FF));
        let mut canvas = plain(8, 8, Color::BLACK);
        canvas.lay(&layer, (0, 3));
        assert_eq!(canvas.pixel(3, 2), Some(Color::BLACK));
        assert_eq!(canvas.pixel(3, 3).map(|color| color.red), Some(0x80));
        assert_eq!(canvas.pixel(0, 4), Some(Color::BLACK));
        let mut beside = plain(8, 8, Color::BLACK);
        beside.lay(&layer, (-3, -2));
        assert_eq!(beside.pixel(0, 1).map(|color| color.red), Some(0x80));
        assert_eq!(beside.pixel(3, 1), Some(Color::BLACK));
        assert_eq!(beside.pixel(0, 2), Some(Color::BLACK));
        for away in [(0, -9), (0, 9), (-9, 0), (9, 0), (-8, -8)] {
            beside.lay(&layer, away);
        }
    }

    #[test]
    fn an_opaque_layer_is_copied_and_a_clear_one_changes_nothing() {
        let mut layer = plain(40, 4, Color::WHITE);
        for x in 20..40 {
            for y in 0..4 {
                let at = (y * 40 + x) * 4;
                layer.rgba_mut()[at..at + 4].fill(0);
            }
        }
        let mut canvas = plain(64, 8, Color::rgb(0x10_20_30));
        canvas.lay(&layer, (5, 2));
        assert_eq!(canvas.pixel(24, 3), Some(Color::WHITE));
        assert_eq!(canvas.pixel(25, 3), Some(Color::rgb(0x10_20_30)));
    }

    #[test]
    fn glass_and_what_is_on_it_are_laid_as_if_one_after_the_other() {
        let mut under = Canvas::new(40, 30);
        under.shade_each(|x, y| Color::rgb((x * 6) << 16 | (y * 8) << 8));
        let glass = plain(40, 30, Color::rgb(0xC0_D0_E0));
        let mut layer = Canvas::new(40, 20);
        layer.fill(Rect::new(5.0, 4.0, 20.0, 12.0), 5.0, Color::argb(0xB0_FF_20_10));
        for (amount, down) in [(0.0, 0), (0.4, -7), (1.0, 15)] {
            let mut apart = Canvas::new(40, 30);
            apart.copy_from(&under);
            apart.mix(&glass, amount);
            apart.lay(&layer, (0, down));
            let mut at_once = Canvas::new(40, 30);
            at_once.lay_glass((&under, &glass), amount, (&layer, down));
            assert!(at_once.rgba() == apart.rgba(), "{amount} of it, {down} down");
        }
    }

    #[test]
    fn layers_over_a_ground_are_as_if_laid_one_after_another_in_the_rows_asked() {
        let mut ground = Canvas::new(40, 30);
        ground.shade_each(|x, y| Color::rgb((x * 6) << 16 | (y * 8) << 8));
        let mut faint = Canvas::new(12, 9);
        faint.fill(Rect::new(1.0, 1.0, 10.0, 7.0), 3.0, Color::argb(0x90_20_FF_40));
        let solid = plain(7, 20, Color::WHITE);
        let layers = [(&faint, (-4, 2)), (&solid, (5, -6)), (&faint, (6, 8)), (&faint, (60, 2))];
        let mut apart = Canvas::new(40, 30);
        apart.copy_from(&ground);
        for (layer, at) in &layers {
            apart.lay(layer, *at);
        }
        let mut at_once = Canvas::new(40, 30);
        at_once.lay_over(&ground, 0..99, &layers);
        assert_eq!(at_once.rgba(), apart.rgba());
        let mut part = plain(40, 30, Color::BLACK);
        part.lay_over(&ground, 4..9, &layers);
        assert_eq!(part.pixel(6, 3), Some(Color::BLACK), "over the rows asked");
        assert_eq!(part.pixel(6, 9), Some(Color::BLACK), "under them");
        assert_eq!(part.rgba()[4 * 160..9 * 160], apart.rgba()[4 * 160..9 * 160]);
    }

    #[test]
    fn a_veil_is_as_thick_on_each_row_as_was_said_and_nowhere_else() {
        let mut canvas = plain(30, 12, Color::WHITE);
        canvas.veil(Color::BLACK, 4..99, |row| (row as f32 - 4.0) / 4.0);
        let light = |row| canvas.pixel(17, row).unwrap();
        assert_eq!([0, 3, 4].map(light), [Color::WHITE; 3]);
        assert_eq!([5, 6, 7].map(|row| light(row).red), [191, 127, 63]);
        assert_eq!([8, 11].map(light), [Color::BLACK; 2], "no more than all of it");
    }

    #[test]
    fn a_part_cut_out_is_put_back_where_it_was() {
        let mut canvas = Canvas::new(20, 20);
        canvas.shade_each(|x, y| Color::rgb((x << 16) | (y << 8)));
        let before = canvas.rgba().to_vec();
        let part = canvas.cropped(Rect::new(4.0, 5.0, 9.0, 7.0)).unwrap();
        canvas.fill(Rect::new(4.0, 5.0, 9.0, 7.0), 0.0, Color::WHITE);
        canvas.paste(&part, (4, 5));
        assert_eq!(canvas.rgba(), before);
    }

    #[test]
    fn ink_is_only_in_all_of_its_boxes() {
        let mut canvas = plain(60, 40, Color::WHITE);
        let button = (Rect::new(10.0, 10.0, 40.0, 20.0), Corners::all(10.0));
        let circle = (Rect::new(0.0, 0.0, 40.0, 40.0), Corners::all(20.0));
        canvas.ink(Color::argb(0x80_00_00_00), &[button, circle]);
        let red = |x, y| canvas.pixel(x, y).unwrap().red;
        assert!((126..=128).contains(&red(25, 20)), "in both: {}", red(25, 20));
        assert_eq!(red(45, 20), 255, "out of the circle");
        assert_eq!(red(25, 5), 255, "out of the button");
        assert_eq!(red(10, 10), 255, "its corner");
    }
}
