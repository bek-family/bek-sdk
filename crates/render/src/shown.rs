//! A frame put in a screen's memory, which the processor writes slowly and
//! reads more slowly still: each row once, from its first pixel to its
//! last, and none read back.

use std::ops::Range;

use crate::{Canvas, bands};

/// A screen's memory.
pub struct Memory<'a> {
    pub pixels: &'a mut [u8],
    /// How many bytes after a row the next one is.
    pub pitch: usize,
    pub order: Order,
}

/// The order a pixel's channels are in, the fourth of them not looked at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// Red first, as a canvas has them.
    Rgba,
    /// Blue first, as most computers' screens have them.
    Bgra,
}

impl Canvas {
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
}

/// A row of RGBA pixels put in a screen's memory, in its order.
pub(crate) fn put_row(row: &[u8], onto: &mut [u8], order: Order) {
    match order {
        Order::Rgba => onto.copy_from_slice(row),
        Order::Bgra => {
            for (onto, pixel) in onto.as_chunks_mut::<4>().0.iter_mut().zip(row.as_chunks::<4>().0)
            {
                *onto = [pixel[2], pixel[1], pixel[0], 0xFF];
            }
        }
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
}
