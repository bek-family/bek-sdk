//! A page that scrolls, kept as it is drawn: its rows go round in its
//! memory, so that a page that moves up or down whole is moved by where it
//! begins, with no pixel of it touched, and only the rows that come into
//! sight are put in it.

use crate::{Canvas, Cells, bands};

/// What is in a part of a canvas, kept.
#[derive(Debug)]
pub struct Roll {
    place: Cells,
    pixels: Vec<u8>,
    /// The row of its memory its first row is in.
    first: usize,
}

impl Roll {
    /// Black, for what is in `place` of a canvas.
    #[must_use]
    pub fn new(place: Cells) -> Self {
        let pixels = vec![0; place.width as usize * place.height as usize * 4];
        Self { place, pixels, first: 0 }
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

    /// Where in its memory its row `row` begins.
    fn start_of(&self, row: usize) -> usize {
        (self.first + row) % self.place.height as usize * self.place.width as usize * 4
    }

    /// The columns and the rows of it that are in `cells` of its canvas.
    fn within(&self, cells: Cells) -> Option<(std::ops::Range<usize>, std::ops::Range<usize>)> {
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
        let (place, stride) = (roll.place, self.width() as usize * 4);
        let columns = place.x as usize * 4..(place.x + place.width) as usize * 4;
        let rows = place.y as usize * stride..(place.y + place.height) as usize * stride;
        bands::each(&mut self.rgba_mut()[rows], stride, |first, rows| {
            for (index, row) in rows.chunks_exact_mut(stride).enumerate() {
                let from = roll.start_of(first + index);
                row[columns.clone()].copy_from_slice(&roll.pixels[from..][..columns.len()]);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, Rect};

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
}
