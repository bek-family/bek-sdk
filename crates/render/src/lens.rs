//! A picture seen through a magnifying glass: part of it put in a screen's
//! memory as large as all of the screen. Every row of the screen is worked
//! out of two of the picture's, which the rows after it are mostly worked
//! out of too, so each of those is stretched across once and kept while it
//! is needed.

use std::ops::Range;

use crate::card::{AT_ONCE, Place, mix_rows, place, taken, taken_at_once};
use crate::shown::put_row;
use crate::{Canvas, Memory, Order, bands};

/// The part of a picture a screen shows: from (`left`, `top`) of it, and
/// how many times as large.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    pub left: f32,
    pub top: f32,
    pub zoom: f32,
}

impl Lens {
    /// The place in the picture that is seen at `at` on the screen.
    #[must_use]
    pub fn seen_at(self, at: (f32, f32)) -> (f32, f32) {
        (self.left + at.0 / self.zoom, self.top + at.1 / self.zoom)
    }

    /// The rows of a screen of `height` that `rows` of the picture are seen
    /// in; none, when they are out of sight.
    #[must_use]
    pub fn rows_seeing(self, rows: Range<u32>, height: u32) -> Option<Range<u32>> {
        // A row is mixed in those beside it too.
        let edge = |row: f32| ((row - self.top) * self.zoom).clamp(0.0, height as f32);
        let first = edge(rows.start as f32 - 1.0).floor() as u32;
        let last = edge(rows.end as f32 + 1.0).ceil() as u32;
        (!rows.is_empty() && first < last).then_some(first..last)
    }

    /// The rows of a picture of `height` that `rows` of the screen are
    /// worked out of.
    #[must_use]
    pub fn rows_seen(self, rows: Range<u32>, height: u32) -> Range<u32> {
        let row = |row: u32| (self.top + row as f32 / self.zoom).clamp(0.0, height as f32);
        let last = (row(rows.end) + 2.0).min(height as f32);
        (row(rows.start) - 1.0).max(0.0) as u32..last as u32
    }
}

impl Canvas {
    /// The `rows` of a screen as large as this picture, opaque, put in its
    /// memory as `lens` shows them.
    pub fn put_through(&self, lens: Lens, rows: Range<u32>, memory: &mut Memory<'_>) {
        let (stride, pitch, order) = (self.width() as usize * 4, memory.pitch, memory.order);
        let (first, last) = (rows.start as usize, rows.end.min(self.height()) as usize);
        if first >= last {
            return;
        }
        let (width, height, step) = (self.width(), self.height(), 1.0 / lens.zoom);
        let (across, before) = ((width as usize).saturating_sub(2), height as usize - 1);
        let start = -lens.left * lens.zoom;
        let places: Vec<Place> =
            (0..width as usize).map(|x| place(x, start, step, width, across)).collect();
        let end = ((last - 1) * pitch + stride).min(memory.pixels.len());
        bands::each(&mut memory.pixels[first * pitch..end], pitch, |from, band| {
            let mut stretched = Stretched::new(self, &places);
            let mut mixed = vec![0; if order == Order::Rgba { 0 } else { stride }];
            for (index, row) in band.chunks_mut(pitch).enumerate() {
                let y = first + from + index;
                let at = place(y, -lens.top * lens.zoom, step, height, before);
                let (above, below) = stretched.rows(at.first);
                let row = &mut row[..stride];
                if order == Order::Rgba {
                    mix_rows(row, above, below, at.part);
                } else {
                    mix_rows(&mut mixed, above, below, at.part);
                    put_row(&mixed, row, order);
                }
            }
        });
    }
}

/// Two rows of a picture, one after the other, stretched across.
struct Stretched<'a> {
    picture: &'a Canvas,
    places: &'a [Place],
    /// The picture's rows in `rows`, the first of the two first.
    of: [Option<usize>; 2],
    rows: [Vec<u8>; 2],
}

impl<'a> Stretched<'a> {
    fn new(picture: &'a Canvas, places: &'a [Place]) -> Self {
        let row = || vec![0; places.len() * 4];
        Self { picture, places, of: [None; 2], rows: [row(), row()] }
    }

    /// The row `first` and the one after it, or it again at the end.
    fn rows(&mut self, first: usize) -> (&[u8], &[u8]) {
        let next = (first + 1).min(self.picture.height() as usize - 1);
        if self.of[1] == Some(first) {
            self.of.swap(0, 1);
            self.rows.swap(0, 1);
        }
        for (slot, wanted) in [first, next].into_iter().enumerate() {
            if self.of[slot] != Some(wanted) {
                self.of[slot] = Some(wanted);
                stretch(self.picture, wanted, self.places, &mut self.rows[slot]);
            }
        }
        (&self.rows[0], &self.rows[1])
    }
}

/// The row `y` of `picture`, each pixel of `onto` from its place in it.
fn stretch(picture: &Canvas, y: usize, places: &[Place], onto: &mut [u8]) {
    let stride = picture.width() as usize * 4;
    let row = picture.rgba()[y * stride..][..stride].as_chunks::<4>().0;
    let (many, rest) = onto.as_chunks_mut::<4>().0.as_chunks_mut::<AT_ONCE>();
    let (many_places, rest_places) = places.as_chunks::<AT_ONCE>();
    for (pixels, places) in many.iter_mut().zip(many_places) {
        *pixels = taken_at_once(row, places);
    }
    for (pixel, place) in rest.iter_mut().zip(rest_places) {
        *pixel = taken(row, *place);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, Rect};

    fn put(canvas: &Canvas, lens: Lens, rows: Range<u32>, order: Order) -> Vec<u8> {
        let stride = canvas.width() as usize * 4;
        let mut pixels = vec![7; canvas.height() as usize * stride];
        canvas.put_through(lens, rows, &mut Memory { pixels: &mut pixels, pitch: stride, order });
        pixels
    }

    fn picture() -> Canvas {
        let mut canvas = Canvas::new(40, 60);
        canvas.shade_each(|x, y| Color::rgb((x * 6) << 16 | (y * 4) << 8 | (x + y)));
        canvas
    }

    #[test]
    fn a_picture_as_large_as_it_is_is_put_as_it_is() {
        let canvas = picture();
        let lens = Lens { left: 0.0, top: 0.0, zoom: 1.0 };
        assert_eq!(put(&canvas, lens, 0..60, Order::Rgba), canvas.rgba());
        let blue_first = put(&canvas, lens, 0..60, Order::Bgra);
        assert_eq!(blue_first[..4], [canvas.rgba()[2], canvas.rgba()[1], canvas.rgba()[0], 255]);
    }

    #[test]
    fn what_is_seen_through_it_is_the_part_it_is_over_as_many_times_as_large() {
        let mut canvas = Canvas::new(40, 60);
        canvas.clear(Color::BLACK);
        canvas.fill(Rect::new(20.0, 30.0, 10.0, 10.0), 0.0, Color::WHITE);
        let lens = Lens { left: 15.0, top: 25.0, zoom: 2.0 };
        let pixels = put(&canvas, lens, 0..60, Order::Rgba);
        let at = |x: usize, y: usize| pixels[(y * 40 + x) * 4];
        assert_eq!((at(5, 20), at(20, 5)), (0, 0), "beside it");
        assert_eq!((at(12, 12), at(28, 28)), (255, 255), "all of it, twice as large");
        assert_eq!(at(32, 20), 0, "and past it");
        assert_eq!(lens.seen_at((10.0, 10.0)), (20.0, 30.0));
    }

    #[test]
    fn the_rows_asked_for_are_those_the_whole_has_there() {
        let (canvas, lens) = (picture(), Lens { left: 7.3, top: 11.9, zoom: 2.7 });
        let whole = put(&canvas, lens, 0..60, Order::Rgba);
        let some = put(&canvas, lens, 17..41, Order::Rgba);
        let stride = 40 * 4;
        assert_eq!(some[17 * stride..41 * stride], whole[17 * stride..41 * stride]);
        assert!(some[..17 * stride].iter().chain(&some[41 * stride..]).all(|byte| *byte == 7));
    }

    #[test]
    fn a_row_that_changed_is_seen_in_the_rows_said_and_in_no_other() {
        let lens = Lens { left: 3.0, top: 11.9, zoom: 2.7 };
        let mut canvas = picture();
        let before = put(&canvas, lens, 0..60, Order::Rgba);
        for changed in 0..60u32 {
            canvas.fill(Rect::new(0.0, changed as f32, 40.0, 1.0), 0.0, Color::WHITE);
            let after = put(&canvas, lens, 0..60, Order::Rgba);
            let differs = |y: &u32| {
                let row = *y as usize * 160..(*y as usize + 1) * 160;
                before[row.clone()] != after[row]
            };
            let seen = lens.rows_seeing(changed..changed + 1, 60).unwrap_or(0..0);
            assert!((0..60).filter(differs).all(|y| seen.contains(&y)), "{changed}: {seen:?}");
            for y in seen.clone() {
                let of = lens.rows_seen(y..y + 1, 60);
                assert!(!differs(&y) || of.contains(&changed), "{y} of {of:?}");
            }
            canvas = picture();
        }
    }
}
