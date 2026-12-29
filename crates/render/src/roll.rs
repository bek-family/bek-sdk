//! A page that scrolls, kept as it is drawn: its rows go round in its
//! memory, so that a page that moves up or down whole is moved by where it
//! begins, with no pixel of it touched, and only the rows that come into
//! sight are put in it. Nothing over it, it is put in a screen's memory as
//! it is, not first in a canvas.

use std::ops::Range;

use crate::shown::put_row;
use crate::{Canvas, Cells, Memory, bands};

/// What is in a part of a canvas, kept.
#[derive(Debug)]
pub struct Roll {
    place: Cells,
    pixels: Vec<u8>,
    /// How much of its memory is before its rows: what a canvas has above
    /// them, when it is as large as one.
    above: usize,
    /// The row of its memory its first row is in.
    first: usize,
}

impl Roll {
    /// Black, for what is in `place` of a canvas.
    #[must_use]
    pub fn new(place: Cells) -> Self {
        let pixels = vec![0; place.width as usize * place.height as usize * 4];
        Self { place, pixels, above: 0, first: 0 }
    }

    /// The same, of `canvas`: its memory, where it is as wide, is such that
    /// all of it can be had from one like that without a pixel copied.
    #[must_use]
    pub fn of(canvas: &Canvas, place: Cells) -> Self {
        if place.width != canvas.width() {
            return Self::new(place);
        }
        let above = place.y as usize * place.width as usize * 4;
        Self { place, pixels: vec![0; canvas.rgba().len()], above, first: 0 }
    }

    /// The part of a canvas it keeps.
    #[must_use]
    pub fn place(&self) -> Cells {
        self.place
    }

    /// What is in `area` moved by whole pixels, what leaves it lost. What it
    /// leaves bare may have anything in it, until it is taken anew.
    pub fn shift(&mut self, area: Cells, (dx, dy): (i32, i32)) {
        let Some((columns, rows)) = self.within(area) else {
            return;
        };
        let (wide, high) = (columns.len() as i32, rows.len() as i32);
        if dx.abs() >= wide || dy.abs() >= high {
            return;
        }
        let all = self.place.height as usize;
        if dx == 0 && rows.len() == all && columns.len() == self.place.width as usize {
            self.first = (self.first as i32 - dy).rem_euclid(all as i32) as usize;
            return;
        }
        let first = columns.start + dx.min(0).unsigned_abs() as usize;
        let taken = first * 4..(first + (wide - dx.abs()) as usize) * 4;
        let put = (first as i32 + dx) as usize * 4;
        let mut row = |from: usize| {
            let to = self.start_of((from as i32 + dy) as usize) + put;
            let from = self.start_of(from);
            self.pixels.copy_within(from + taken.start..from + taken.end, to);
        };
        let (top, bottom) = (rows.start as i32, rows.end as i32);
        let from = (top - dy.min(0)) as usize..(bottom - dy.max(0)) as usize;
        // From the end it moves to, so that none is written over before it
        // is read.
        if dy > 0 { from.rev().for_each(&mut row) } else { from.for_each(&mut row) }
    }

    /// All that `canvas` has where it is from; what `canvas` has after is
    /// not to be counted on.
    pub fn take_all(&mut self, canvas: &mut Canvas) {
        let same = self.pixels.len() == canvas.rgba().len();
        if same && self.place.width == canvas.width() {
            canvas.trade(&mut self.pixels);
            self.first = 0;
        } else {
            self.take(canvas, self.place);
        }
    }

    /// What `canvas` has in `place`, as far as that is kept.
    pub fn take(&mut self, canvas: &Canvas, place: Cells) {
        let Some((columns, rows)) = self.within(place) else {
            return;
        };
        let stride = canvas.width() as usize * 4;
        let bytes = columns.start * 4..columns.end * 4;
        for row in rows {
            let from = (self.place.y as usize + row) * stride + self.place.x as usize * 4;
            let source = &canvas.rgba()[from + bytes.start..from + bytes.end];
            let to = self.start_of(row);
            self.pixels[to + bytes.start..to + bytes.end].copy_from_slice(source);
        }
    }

    /// Its rows among `rows` of its canvas put in a screen's memory, where
    /// they are on the canvas, as `Canvas::put` puts a canvas's rows.
    pub fn put(&self, rows: Range<u32>, memory: &mut Memory<'_>) {
        let Some((columns, rows)) = self.within(Cells {
            x: self.place.x,
            y: rows.start,
            width: self.place.width,
            height: rows.end.saturating_sub(rows.start),
        }) else {
            return;
        };
        let (pitch, order) = (memory.pitch, memory.order);
        let (left, width) = ((self.place.x as usize + columns.start) * 4, columns.len() * 4);
        let first = self.place.y as usize + rows.start;
        let end = ((first + rows.len() - 1) * pitch + left + width).min(memory.pixels.len());
        bands::each(&mut memory.pixels[first * pitch..end], pitch, |from, band| {
            for (index, row) in band.chunks_mut(pitch).enumerate() {
                let start = self.start_of(rows.start + from + index) + columns.start * 4;
                put_row(&self.pixels[start..][..width], &mut row[left..left + width], order);
            }
        });
    }

    /// Where in its memory its row `row` begins.
    fn start_of(&self, row: usize) -> usize {
        let row = (self.first + row) % self.place.height as usize;
        self.above + row * self.place.width as usize * 4
    }

    /// The columns and the rows of it that are in `cells` of its canvas.
    fn within(&self, cells: Cells) -> Option<(Range<usize>, Range<usize>)> {
        let meet = |from: u32, count: u32, mine: u32, all: u32| {
            let start = from.max(mine).min(mine + all) - mine;
            let end = (from + count).clamp(mine, mine + all) - mine;
            (start < end).then_some(start as usize..end as usize)
        };
        let place = self.place;
        let columns = meet(cells.x, cells.width, place.x, place.width)?;
        Some((columns, meet(cells.y, cells.height, place.y, place.height)?))
    }
}

impl Canvas {
    /// What `roll` keeps, put where it is from.
    ///
    /// # Panics
    ///
    /// When that is not on the canvas.
    pub fn unroll(&mut self, roll: &Roll) {
        self.unroll_rows(roll, roll.place.y..roll.place.y + roll.place.height);
    }

    /// What `roll` keeps of `rows` of the canvas, put where it is from.
    ///
    /// # Panics
    ///
    /// When that is not on the canvas.
    pub fn unroll_rows(&mut self, roll: &Roll, rows: Range<u32>) {
        let place = roll.place;
        let (top, bottom) = (rows.start.max(place.y), rows.end.min(place.y + place.height));
        if top >= bottom {
            return;
        }
        let stride = self.width() as usize * 4;
        let columns = place.x as usize * 4..(place.x + place.width) as usize * 4;
        let bytes = top as usize * stride..bottom as usize * stride;
        let skipped = (top - place.y) as usize;
        bands::each(&mut self.rgba_mut()[bytes], stride, |first, rows| {
            for (index, row) in rows.chunks_exact_mut(stride).enumerate() {
                let from = roll.start_of(skipped + first + index);
                row[columns.clone()].copy_from_slice(&roll.pixels[from..][..columns.len()]);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, Order, Rect};

    const PLACE: Cells = Cells { x: 2, y: 3, width: 12, height: 9 };

    /// A canvas no two pixels of which are alike, `seed` another's.
    fn canvas(seed: u32) -> Canvas {
        let mut canvas = Canvas::new(16, 16);
        canvas.shade_each(|x, y| Color::rgb((seed << 16) | (y << 8) | x));
        canvas
    }

    /// What is in `roll`, on a black canvas.
    fn shown(roll: &Roll) -> Canvas {
        let mut canvas = Canvas::new(16, 16);
        canvas.clear(Color::BLACK);
        canvas.unroll(roll);
        canvas
    }

    /// What a move of `area` by (`dx`, `dy`) leaves bare: rows at its top or
    /// foot, and columns at a side.
    fn bare(area: Cells, (dx, dy): (i32, i32)) -> [Cells; 2] {
        let (wide, high) = (dx.unsigned_abs(), dy.unsigned_abs());
        let y = if dy < 0 { area.y + area.height - high.min(area.height) } else { area.y };
        let x = if dx < 0 { area.x + area.width - wide } else { area.x };
        let rows = Cells { y, height: high.min(area.height), ..area };
        [rows, Cells { x, width: wide, ..area }]
    }

    #[test]
    fn all_of_a_canvas_is_had_without_a_copy_where_it_is_as_wide() {
        for place in [Cells { x: 0, y: 3, width: 16, height: 9 }, PLACE] {
            let mut roll = Roll::of(&canvas(0), place);
            roll.shift(place, (0, -4));
            let (plain, mut given) = (canvas(1), canvas(1));
            let name = given.name();
            roll.take_all(&mut given);
            assert_eq!(given.stamp(), Some(name), "it is known as it was");
            let (kept, mut same) = (shown(&roll), Canvas::new(16, 16));
            same.clear(Color::BLACK);
            same.take(&plain, place);
            assert_eq!(kept.rgba(), same.rgba(), "{place:?}");
        }
    }

    #[test]
    fn it_moves_and_is_mended_as_a_canvas_is() {
        let (whole, part) = (PLACE, Cells { x: 4, y: 5, width: 6, height: 5 });
        let moves = [
            (whole, (0, -4)),
            (whole, (0, -4)),
            (part, (0, 2)),
            (whole, (0, 7)),
            (part, (-3, -1)),
            (whole, (2, 1)),
            (part, (0, -9)),
        ];
        let mut roll = Roll::new(PLACE);
        roll.take(&canvas(1), Cells { x: 0, y: 0, width: 16, height: 16 });
        let mut plain = shown(&roll);
        for (seed, (area, by)) in moves.into_iter().enumerate() {
            let new = canvas(seed as u32 + 2);
            roll.shift(area, by);
            let rect = |cells: Cells| {
                let Cells { x, y, width, height } = cells;
                Rect::new(x as f32, y as f32, width as f32, height as f32)
            };
            plain.shift(rect(area), by);
            for mended in bare(area, by) {
                roll.take(&new, mended);
                plain.take(&new, mended);
            }
            assert!(shown(&roll).rgba() == plain.rgba(), "after move {seed}");
        }
    }

    #[test]
    fn it_is_put_on_a_screen_as_its_canvas_would_be() {
        let mut roll = Roll::new(PLACE);
        roll.take(&canvas(1), Cells { x: 0, y: 0, width: 16, height: 16 });
        roll.shift(PLACE, (0, -5));
        roll.take(&canvas(2), Cells { y: PLACE.y + PLACE.height - 5, height: 5, ..PLACE });
        let whole = shown(&roll);
        // Rows across its top, and some of its own, in a screen whose rows
        // are longer than a canvas's: what is not its is not touched.
        for (rows, order) in [(0..16, Order::Rgba), (5..8, Order::Bgra), (10..12, Order::Rgba)] {
            let (mut put, mut put_whole) = (vec![7; 16 * 70], vec![7; 16 * 70]);
            roll.put(rows.clone(), &mut Memory { pixels: &mut put, pitch: 70, order });
            whole.put(rows.clone(), &mut Memory { pixels: &mut put_whole, pitch: 70, order });
            for y in 0..16 {
                let row = |pixels: &[u8]| pixels[y * 70..][..64].to_vec();
                let mine = rows.contains(&(y as u32))
                    && (PLACE.y..PLACE.y + PLACE.height).contains(&(y as u32));
                if mine {
                    let columns = PLACE.x as usize * 4..(PLACE.x + PLACE.width) as usize * 4;
                    assert_eq!(row(&put)[columns.clone()], row(&put_whole)[columns], "row {y}");
                } else {
                    assert!(row(&put).iter().all(|byte| *byte == 7), "row {y} is not its");
                }
            }
        }
    }

    #[test]
    fn some_of_its_rows_are_put_back_where_they_are_from() {
        let mut roll = Roll::new(PLACE);
        roll.take(&canvas(1), Cells { x: 0, y: 0, width: 16, height: 16 });
        roll.shift(PLACE, (0, 3));
        let (whole, before) = (shown(&roll), canvas(9));
        let mut part = canvas(9);
        part.unroll_rows(&roll, 6..9);
        let columns = PLACE.x as usize * 4..(PLACE.x + PLACE.width) as usize * 4;
        for y in 0..16 {
            let row = |canvas: &Canvas| canvas.rgba()[y * 64..][..64].to_vec();
            let mut expected = row(&before);
            if (6..9).contains(&y) {
                expected[columns.clone()].copy_from_slice(&row(&whole)[columns.clone()]);
            }
            assert_eq!(row(&part), expected, "row {y}");
        }
    }
}
