//! A screen turning from one way it lies to another, as a phone's does when
//! its holder turns it: what was on it turns and fades into what comes, both
//! in one box, which goes from the shape of the one to that of the other.
//! Worked out for every other pixel each way, of pictures half as large: at
//! the pace it moves none is missed, and every frame is made in time.

use crate::shown::ordered;
use crate::{Canvas, Memory, Turn, bands};

/// How many pixels, across and down, one of a picture's is.
const HALF: usize = 2;
/// The part of the way in which one fades into the other.
const FADE: (f32, f32) = (0.1, 0.6);
/// What a picture's pixels, and how much of one is seen, are counted in.
const ONE: i32 = 256;

/// The two pictures, and which way each lies.
pub struct Spin {
    old: Half,
    new: Half,
    turns: (f32, f32),
}

/// A canvas's picture, half as large.
struct Half {
    across: i32,
    down: i32,
    pixels: Vec<[u8; 4]>,
}

impl Turn {
    /// The angle, in quarters of a circle clockwise, a canvas is at on the
    /// screen as it lies so.
    fn quarters(self) -> f32 {
        match self {
            Turn::Upright => 0.0,
            Turn::Left => 1.0,
            Turn::Right => -1.0,
        }
    }
}

impl Spin {
    /// From `old`, as it lies, to `new`.
    #[must_use]
    pub fn new(old: (&Canvas, Turn), new: (&Canvas, Turn)) -> Self {
        Self {
            old: Half::of(old.0),
            new: Half::of(new.0),
            turns: (old.1.quarters(), new.1.quarters()),
        }
    }

    /// The whole screen, `width` by `height` as it stands, `progress` of the
    /// way, put in its `memory`.
    pub fn put(&self, progress: f32, (width, height): (u32, u32), memory: &mut Memory<'_>) {
        let between = |from: f32, to: f32| from + (to - from) * progress;
        let angle = between(self.turns.0, self.turns.1) * std::f32::consts::FRAC_PI_2;
        let (sine, cosine) = angle.sin_cos();
        let box_across = between(self.old.across as f32, self.new.across as f32);
        let box_down = between(self.old.down as f32, self.new.down as f32);
        let seen = ((progress - FADE.0) / (FADE.1 - FADE.0)).clamp(0.0, 1.0);
        let seen = (seen * ONE as f32) as i32;
        let (columns, rows) = (width as usize / HALF, height as usize / HALF);
        let (pitch, order) = (memory.pitch, memory.order);
        let end = (rows * HALF * pitch).min(memory.pixels.len());
        // Where a place is in the box, from 0 to 1 each way, and how much
        // farther the next to the right is.
        let step = (cosine / box_across, -sine / box_down);
        bands::each(&mut memory.pixels[..end], pitch * HALF, |from, band| {
            let mut line = vec![[0; 4]; columns];
            for (index, pair) in band.chunks_mut(pitch * HALF).enumerate() {
                let y = (from + index) as f32 + 0.5 - rows as f32 / 2.0;
                let x = 0.5 - columns as f32 / 2.0;
                let first = (
                    (x * cosine + y * sine) / box_across + 0.5,
                    (y * cosine - x * sine) / box_down + 0.5,
                );
                self.line(&mut line, first, step, seen);
                for row in pair.chunks_mut(pitch) {
                    let onto = row.as_chunks_mut::<4>().0.as_chunks_mut::<HALF>().0;
                    for (onto, pixel) in onto.iter_mut().zip(&line) {
                        *onto = [ordered(*pixel, order); HALF];
                    }
                }
            }
        });
    }

    /// A line of the screen: its first place in the box, how much farther
    /// each next one is, and how much of the new picture is seen.
    fn line(&self, line: &mut [[u8; 4]], first: (f32, f32), step: (f32, f32), seen: i32) {
        for (index, pixel) in line.iter_mut().enumerate() {
            let along = index as f32;
            let at = (first.0 + step.0 * along, first.1 + step.1 * along);
            let inside = (0.0..1.0).contains(&at.0) && (0.0..1.0).contains(&at.1);
            *pixel = if !inside {
                [0, 0, 0, 0xFF]
            } else if seen <= 0 {
                self.old.at(at)
            } else if seen >= ONE {
                self.new.at(at)
            } else {
                mixed(self.old.at(at), self.new.at(at), seen)
            };
        }
    }
}

impl Half {
    fn of(canvas: &Canvas) -> Self {
        let (across, down) = (canvas.width() as usize / HALF, canvas.height() as usize / HALF);
        let row = canvas.width() as usize;
        let source = canvas.rgba().as_chunks::<4>().0;
        let mut pixels = vec![[0; 4]; across * down];
        bands::each(&mut pixels, across.max(1), |from, band| {
            for (index, onto) in band.chunks_mut(across.max(1)).enumerate() {
                let above = &source[(from + index) * HALF * row..][..row];
                let below = &source[((from + index) * HALF + 1) * row..][..row];
                let pairs = above.as_chunks::<HALF>().0.iter().zip(below.as_chunks::<HALF>().0);
                for (onto, ([a, b], [c, d])) in onto.iter_mut().zip(pairs) {
                    *onto = std::array::from_fn(|at| {
                        let sum: u16 = [a, b, c, d].iter().map(|each| u16::from(each[at])).sum();
                        (sum / 4) as u8
                    });
                }
            }
        });
        Self { across: across as i32, down: down as i32, pixels }
    }

    /// The color at a place of it, each way from 0 to 1, between its
    /// pixels.
    fn at(&self, (across, down): (f32, f32)) -> [u8; 4] {
        let place = |along: f32, most: i32| {
            let place = (along * (most * ONE) as f32) as i32 - ONE / 2;
            let place = place.clamp(0, (most - 1) * ONE);
            (place / ONE, place % ONE)
        };
        let ((x, right), (y, lower)) = (place(across, self.across), place(down, self.down));
        let row = |y: i32| {
            let at = (y * self.across + x) as usize;
            let next = at + usize::from(x + 1 < self.across);
            mixed(self.pixels[at], self.pixels[next], right)
        };
        let above = row(y);
        if lower == 0 { above } else { mixed(above, row((y + 1).min(self.down - 1)), lower) }
    }
}

/// `one` with so much of `other` over it, of `ONE`.
#[inline]
fn mixed(one: [u8; 4], other: [u8; 4], much: i32) -> [u8; 4] {
    std::array::from_fn(|at| {
        let (one, other) = (i32::from(one[at]), i32::from(other[at]));
        (one + ((other - one) * much) / ONE) as u8
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, Order, Rect};

    /// A canvas of one color with its top left quarter of another.
    fn marked(width: u32, height: u32, color: Color, corner: Color) -> Canvas {
        let mut canvas = Canvas::new(width, height);
        canvas.clear(color);
        canvas.fill(Rect::new(0.0, 0.0, width as f32 / 2.0, height as f32 / 2.0), 0.0, corner);
        canvas
    }

    /// The green of the pixel at a place, `progress` of the way from an
    /// upright screen to one on its side.
    fn green(progress: f32, turn: Turn, (x, y): (usize, usize)) -> u8 {
        let (dark, light) = (Color::rgb(0x00_10_00), Color::rgb(0x00_40_00));
        let old = marked(40, 80, dark, light);
        let new = marked(80, 40, Color::rgb(0x00_80_00), Color::rgb(0x00_F0_00));
        let spin = Spin::new((&old, Turn::Upright), (&new, turn));
        let mut pixels = vec![7; 160 * 80];
        let memory = &mut Memory { pixels: &mut pixels, pitch: 160, order: Order::Rgba };
        spin.put(progress, (40, 80), memory);
        pixels[y * 160 + x * 4 + 1]
    }

    #[test]
    fn it_begins_with_the_old_as_it_was_and_ends_with_the_new_as_it_lies() {
        assert_eq!(green(0.0, Turn::Left, (5, 5)), 0x40);
        assert_eq!(green(0.0, Turn::Left, (30, 60)), 0x10);
        // The new one's top left is at the screen's top right, its top to
        // the left; at its bottom left, its top to the right.
        assert_eq!(green(1.0, Turn::Left, (34, 5)), 0xF0);
        assert_eq!(green(1.0, Turn::Left, (5, 5)), 0x80);
        assert_eq!(green(1.0, Turn::Right, (5, 74)), 0xF0);
        assert_eq!(green(1.0, Turn::Right, (34, 5)), 0x80);
    }

    #[test]
    fn on_its_way_what_is_beside_the_box_is_black() {
        assert_eq!(green(0.5, Turn::Left, (1, 1)), 0);
        assert_ne!(green(0.5, Turn::Left, (20, 40)), 0);
    }
}
