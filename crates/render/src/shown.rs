//! A frame put in a screen's memory, which the processor writes slowly and
//! reads more slowly still: each row once, from its first pixel to its
//! last, and none read back.

use std::ops::Range;

use crate::{Canvas, Cells, bands};

/// A screen's memory.
pub struct Memory<'a> {
    pub pixels: &'a mut [u8],
    /// How many bytes after a row the next one is.
    pub pitch: usize,
    pub order: Order,
}

/// The order a pixel's channels are in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// Red first, as a canvas has them.
    Rgba,
    /// Blue first, as most computers' screens have them, all opaque: the
    /// fourth is not looked at.
    Bgra,
    /// Blue first, and how opaque the pixel is, which the others are
    /// multiplied by: a window what is behind shows through (Wayland's
    /// ARGB8888).
    BgraClear,
}

/// Which way up what is drawn lies on the screen of a device held that way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Turn {
    #[default]
    Upright,
    /// The device's top to the left.
    Left,
    /// The device's top to the right.
    Right,
}

impl Turn {
    /// The place on what is drawn, `width` across, of the screen's `at`, on
    /// a screen `screen_width` across.
    #[must_use]
    pub fn place(self, at: (i32, i32), (screen_width, width): (i32, i32)) -> (i32, i32) {
        match self {
            Turn::Upright => at,
            Turn::Left => (at.1, screen_width - 1 - at.0),
            Turn::Right => (width - 1 - at.1, at.0),
        }
    }
}

/// The rows of a canvas read at once as it is turned: as many of its pixels
/// side by side are what the processor's cache takes in one go.
const AT_ONCE: usize = 16;

impl Canvas {
    /// Its `rows`, opaque, put in the memory of a screen it lies on turned:
    /// as high as it is wide, and as wide as it is high.
    pub fn put_turned(&self, rows: Range<u32>, turn: Turn, memory: &mut Memory<'_>) {
        if turn == Turn::Upright {
            return self.put(rows, memory);
        }
        let (across, down) = (self.width() as usize, self.height() as usize);
        let (first, last) = (rows.start as usize, (rows.end as usize).min(down));
        if first >= last {
            return;
        }
        let (source, order, pitch) = (self.rgba().as_chunks::<4>().0, memory.order, memory.pitch);
        let end = ((across - 1) * pitch + down * 4).min(memory.pixels.len());
        bands::each(&mut memory.pixels[..end], pitch, |from, band| {
            for start in (first..last).step_by(AT_ONCE) {
                let rows = start..(start + AT_ONCE).min(last);
                for (index, onto) in band.chunks_mut(pitch).enumerate() {
                    let onto = onto.as_chunks_mut::<4>().0;
                    let y = from + index;
                    if turn == Turn::Left {
                        let onto = &mut onto[down - rows.end..down - rows.start];
                        for (onto, row) in onto.iter_mut().zip(rows.clone().rev()) {
                            *onto = ordered(source[row * across + y], order);
                        }
                    } else {
                        let column = across - 1 - y;
                        for (onto, row) in onto[rows.clone()].iter_mut().zip(rows.clone()) {
                            *onto = ordered(source[row * across + column], order);
                        }
                    }
                }
            }
        });
    }

    /// Its `rows`, opaque, put in a screen's memory.
    pub fn put(&self, rows: Range<u32>, memory: &mut Memory<'_>) {
        let (stride, pitch) = (self.width() as usize * 4, memory.pitch);
        let order = memory.order;
        let (first, last) = (rows.start as usize, rows.end.min(self.height()) as usize);
        if first >= last {
            return;
        }
        let end = ((last - 1) * pitch + stride).min(memory.pixels.len());
        let source = self.rgba();
        bands::each(&mut memory.pixels[first * pitch..end], pitch, |from, band| {
            for (index, row) in band.chunks_mut(pitch).enumerate() {
                let y = first + from + index;
                put_row(&source[y * stride..][..stride], &mut row[..stride], order);
            }
        });
    }

    /// Its pixels in `place`, put where they are in memory as large as it:
    /// what changed of a window, in the buffer it shows next.
    pub fn put_cells(&self, place: Cells, memory: &mut Memory<'_>) {
        let (stride, pitch) = (self.width() as usize * 4, memory.pitch);
        let order = memory.order;
        let right = (place.x + place.width).min(self.width()) as usize * 4;
        let (left, bottom) = (place.x as usize * 4, (place.y + place.height).min(self.height()));
        if left >= right || place.y >= bottom {
            return;
        }
        let first = place.y as usize;
        let end = ((bottom as usize - 1) * pitch + right).min(memory.pixels.len());
        let source = self.rgba();
        bands::each(&mut memory.pixels[first * pitch..end], pitch, |from, band| {
            for (index, row) in band.chunks_mut(pitch).enumerate() {
                let y = first + from + index;
                put_row(&source[y * stride + left..][..right - left], &mut row[left..right], order);
            }
        });
    }
}

/// A row of RGBA pixels put in a screen's memory, in its order.
pub(crate) fn put_row(row: &[u8], onto: &mut [u8], order: Order) {
    match order {
        Order::Rgba => onto.copy_from_slice(row),
        Order::Bgra | Order::BgraClear => {
            for (onto, pixel) in onto.as_chunks_mut::<4>().0.iter_mut().zip(row.as_chunks::<4>().0)
            {
                *onto = ordered(*pixel, order);
            }
        }
    }
}

/// An RGBA pixel as a screen of that order has it.
#[inline]
pub(crate) const fn ordered(pixel: [u8; 4], order: Order) -> [u8; 4] {
    match order {
        Order::Rgba => pixel,
        Order::Bgra => [pixel[2], pixel[1], pixel[0], 0xFF],
        Order::BgraClear => [pixel[2], pixel[1], pixel[0], pixel[3]],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, Rect};

    #[test]
    fn only_the_rows_asked_for_are_put_in_the_screens_order() {
        let mut canvas = Canvas::new(3, 4);
        canvas.clear(Color::rgb(0x01_02_03));
        canvas.fill(Rect::new(0.0, 2.0, 3.0, 1.0), 0.0, Color::rgb(0x0A_0B_0C));
        for (order, pixel) in [(Order::Rgba, [10, 11, 12, 255]), (Order::Bgra, [12, 11, 10, 255])] {
            // Two bytes more a row than its pixels take.
            let mut pixels = vec![7; 4 * 14];
            canvas.put(2..3, &mut Memory { pixels: &mut pixels, pitch: 14, order });
            assert_eq!(pixels[2 * 14..2 * 14 + 4], pixel);
            let others = pixels[..2 * 14].iter().chain(&pixels[2 * 14 + 12..]);
            assert!(others.copied().all(|byte| byte == 7), "nothing else is touched");
        }
    }

    #[test]
    fn a_place_of_a_window_is_put_with_how_opaque_it_is() {
        let mut canvas = Canvas::new(4, 4);
        canvas.fill(Rect::new(1.0, 1.0, 2.0, 2.0), 0.0, Color::rgb(0xFF_80_00).with_alpha(128));
        let mut pixels = vec![7; 4 * 16];
        let memory = &mut Memory { pixels: &mut pixels, pitch: 16, order: Order::BgraClear };
        canvas.put_cells(Cells { x: 1, y: 1, width: 1, height: 9 }, memory);
        let at = |x: usize, y: usize| &pixels[y * 16 + x * 4..][..4];
        let [blue, green, red, alpha] = at(1, 1) else { unreachable!("four bytes a pixel") };
        assert_eq!((*blue, *alpha), (0, 128));
        assert!(red.abs_diff(128) <= 1 && green.abs_diff(64) <= 1, "multiplied: {red} {green}");
        assert_eq!(at(1, 3), [0; 4], "nothing is drawn there: clear");
        assert_eq!((at(0, 1), at(2, 1), at(1, 0)), (&[7; 4][..], &[7; 4][..], &[7; 4][..]));
    }

    #[test]
    fn a_turned_canvas_lies_with_its_top_at_the_side_the_device_is_held_by() {
        // Four across and three down, each pixel its own; the screen three
        // across and four down.
        let mut canvas = Canvas::new(4, 3);
        let color = |x: u32, y: u32| Color::rgb((y * 4 + x + 1) << 8);
        for (x, y) in (0..12).map(|each| (each % 4, each / 4)) {
            canvas.fill(Rect::new(x as f32, y as f32, 1.0, 1.0), 0.0, color(x, y));
        }
        for turn in [Turn::Left, Turn::Right] {
            let mut pixels = vec![0; 4 * 16];
            let memory = &mut Memory { pixels: &mut pixels, pitch: 16, order: Order::Rgba };
            canvas.put_turned(0..2, turn, memory);
            canvas.put_turned(2..3, turn, memory);
            for (x, y) in (0..12).map(|each| (each % 3, each / 3)) {
                let (across, down) = turn.place((x, y), (3, 4));
                let at = y as usize * 16 + x as usize * 4;
                let shown = color(across as u32, down as u32);
                assert_eq!(pixels[at + 1], shown.green, "{turn:?} at {x},{y}");
            }
        }
        // The top left as it is looked at: the device's top right, then.
        assert_eq!(Turn::Left.place((2, 0), (3, 4)), (0, 0));
        assert_eq!(Turn::Right.place((0, 3), (3, 4)), (0, 0));
    }
}
