//! A canvas seen through frosted glass: blurred so far that its detail is
//! gone and its colors stay, with no squares and no bands. It is made
//! smaller first, each of its pixels the mean of those it stands for;
//! blurred there by three box blurs, which come close to a Gaussian; and
//! stretched back between its pixels, all in sixteen bits, the last eight
//! scattered as they are let go. So a whole screen takes a few
//! milliseconds, however far it is blurred.

use crate::{Canvas, bands};

/// The most the canvas is made smaller by, each way.
const MOST_SMALLER: usize = 8;
/// How many pixels of the small canvas the blur reaches at least, for its
/// stretching not to be seen.
const REACH: f32 = 4.0;
/// How many box blurs.
const PASSES: usize = 3;
/// The order a four by four square of pixels is rounded up in, as what
/// they lose grows: an ordered dither (Bayer's).
const SCATTER: [[u32; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

/// A pixel in sixteen bits a channel: 256 times its value.
type Deep = [u16; 4];

/// A small picture of deep pixels.
struct Small {
    width: usize,
    height: usize,
    pixels: Vec<Deep>,
}

impl Canvas {
    /// The canvas blurred, `radius` pixels of it (as CSS's `blur` counts a
    /// shadow's: twice the Gaussian's deviation); what is past its edges
    /// taken to be as its edges are.
    #[must_use]
    pub fn blurred(&self, radius: f32) -> Self {
        let mut blurred = Self::new(self.width(), self.height());
        let smaller = ((radius / REACH) as usize).clamp(1, MOST_SMALLER);
        let mut small = Small::of(self, smaller);
        // Three boxes of this reach each way spread as a Gaussian whose
        // deviation is about as much.
        let reach = (radius / 2.0 / smaller as f32).round() as usize;
        for _ in 0..PASSES {
            small.blur_rows(reach);
            small.blur_columns(reach);
        }
        small.stretch(&mut blurred, smaller);
        blurred
    }

    /// `other`, opaque and of the same size, over this canvas, `amount` of
    /// it (0 to 1), whatever the clip.
    ///
    /// # Panics
    ///
    /// When the sizes differ.
    pub fn mix(&mut self, other: &Self, amount: f32) {
        assert_eq!((self.width(), self.height()), (other.width(), other.height()));
        let part = (amount.clamp(0.0, 1.0) * 256.0).round() as u16;
        match part {
            0 => {}
            256 => self.copy_from(other),
            _ => {
                let (theirs, stride) = (other.rgba(), self.width() as usize * 4);
                bands::each(self.rgba_mut(), stride, |first, rows| {
                    for (mine, theirs) in rows.iter_mut().zip(&theirs[first * stride..]) {
                        let mixed = u16::from(*mine) * (256 - part) + u16::from(*theirs) * part;
                        *mine = (mixed >> 8) as u8;
                    }
                });
            }
        }
    }
}

impl Small {
    /// `canvas` made `smaller` times smaller, each pixel the mean of those
    /// it stands for.
    fn of(canvas: &Canvas, smaller: usize) -> Self {
        let (full_width, full_height) = (canvas.width() as usize, canvas.height() as usize);
        let (width, height) = (full_width.div_ceil(smaller), full_height.div_ceil(smaller));
        let mut pixels = vec![[0; 4]; width * height];
        let source = canvas.rgba();
        bands::each(&mut pixels, width, |first, rows| {
            let mut sums = vec![[0u32; 4]; width];
            for (index, pixels) in rows.chunks_exact_mut(width).enumerate() {
                let top = (first + index) * smaller;
                let tall = smaller.min(full_height - top);
                let stride = full_width * 4;
                sums.fill([0; 4]);
                for row in source[top * stride..][..tall * stride].chunks_exact(stride) {
                    for (sum, cells) in sums.iter_mut().zip(row.chunks(smaller * 4)) {
                        for pixel in cells.as_chunks::<4>().0 {
                            for (sum, channel) in sum.iter_mut().zip(pixel) {
                                *sum += u32::from(*channel);
                            }
                        }
                    }
                }
                for (x, (pixel, sum)) in pixels.iter_mut().zip(&sums).enumerate() {
                    let across = smaller.min(full_width - x * smaller);
                    *pixel = sum.map(|sum| (sum * 256 / (across * tall) as u32) as u16);
                }
            }
        });
        Self { width, height, pixels }
    }

    /// Each pixel the mean of those within `reach` of it along its row.
    fn blur_rows(&mut self, reach: usize) {
        let mut line = Vec::with_capacity(self.width);
        for row in self.pixels.chunks_exact_mut(self.width) {
            line.clear();
            line.extend_from_slice(row);
            let last = line.len() - 1;
            let mut window = Window::at_start(reach, |at| line[at.min(last)]);
            for (x, pixel) in row.iter_mut().enumerate() {
                *pixel = window.mean();
                window.slide(line[(x + reach + 1).min(last)], line[x.saturating_sub(reach)]);
            }
        }
    }

    /// The same down each column.
    fn blur_columns(&mut self, reach: usize) {
        let (width, last) = (self.width, self.height - 1);
        let source = self.pixels.clone();
        let mut windows: Vec<Window> = (0..width)
            .map(|x| Window::at_start(reach, |y| source[y.min(last) * width + x]))
            .collect();
        for (y, row) in self.pixels.chunks_exact_mut(width).enumerate() {
            let entering = &source[(y + reach + 1).min(last) * width..][..width];
            let leaving = &source[y.saturating_sub(reach) * width..][..width];
            for (x, (pixel, window)) in row.iter_mut().zip(&mut windows).enumerate() {
                *pixel = window.mean();
                window.slide(entering[x], leaving[x]);
            }
        }
    }

    /// Drawn over the whole of `canvas`, `larger` times larger, each of its
    /// pixels between the four nearest here.
    fn stretch(&self, canvas: &mut Canvas, larger: usize) {
        let width = canvas.width() as usize;
        let columns: Vec<Between> =
            (0..width).map(|x| Between::of(x, larger, self.width)).collect();
        bands::each(canvas.rgba_mut(), width * 4, |first, rows| {
            let mut line: Vec<[u32; 4]> = vec![[0; 4]; self.width];
            for (index, row) in rows.chunks_exact_mut(width * 4).enumerate() {
                let y = first + index;
                let down = Between::of(y, larger, self.height);
                let (above, below) = (self.row(down.first), self.row(down.second));
                for (mixed, (above, below)) in line.iter_mut().zip(above.iter().zip(below)) {
                    *mixed = std::array::from_fn(|c| down.mix(above[c].into(), below[c].into()));
                }
                stretch_row(row, &line, &columns, SCATTER[y % 4]);
            }
        });
    }

    fn row(&self, y: usize) -> &[Deep] {
        &self.pixels[y * self.width..][..self.width]
    }
}

/// A row worked out between the pixels of a `line` of the small picture.
fn stretch_row(row: &mut [u8], line: &[[u32; 4]], columns: &[Between], scatter: [u32; 4]) {
    for (x, (pixel, column)) in row.as_chunks_mut::<4>().0.iter_mut().zip(columns).enumerate() {
        let (left, right) = (line[column.first], line[column.second]);
        let lost = scatter[x % 4] * 16 + 8;
        for (channel, (left, right)) in pixel.iter_mut().zip(left.iter().zip(right)) {
            *channel = ((column.mix(*left, right) + lost) >> 8).min(255) as u8;
        }
    }
}

/// The pixels within reach of one, summed.
struct Window {
    sums: [u32; 4],
    count: u32,
}

impl Window {
    /// Around the first pixel, those before it taken to be as it is.
    fn at_start(reach: usize, pixel: impl Fn(usize) -> Deep) -> Self {
        let first = pixel(0);
        let before = reach as u32;
        let mut sums = first.map(|channel| u32::from(channel) * before);
        for at in 0..=reach {
            for (sum, channel) in sums.iter_mut().zip(pixel(at)) {
                *sum += u32::from(channel);
            }
        }
        Self { sums, count: 2 * before + 1 }
    }

    fn mean(&self) -> Deep {
        self.sums.map(|sum| (sum / self.count) as u16)
    }

    /// Moved on by a pixel.
    fn slide(&mut self, entering: Deep, leaving: Deep) {
        for (sum, (entering, leaving)) in self.sums.iter_mut().zip(entering.iter().zip(leaving)) {
            *sum = *sum + u32::from(*entering) - u32::from(leaving);
        }
    }
}

/// The two small pixels a pixel is between, and how much of the second it
/// takes, of 256.
#[derive(Clone, Copy)]
struct Between {
    first: usize,
    second: usize,
    part: u32,
}

impl Between {
    /// The pixel `at`, of a picture `larger` times larger than one of
    /// `count` pixels.
    fn of(at: usize, larger: usize, count: usize) -> Self {
        // Middles on middles: half a small pixel before the first one's.
        let place = ((at as f32 + 0.5) / larger as f32 - 0.5).max(0.0);
        let first = (place as usize).min(count - 1);
        let part = ((place - first as f32).min(1.0) * 256.0) as u32;
        Self { first, second: (first + 1).min(count - 1), part }
    }

    fn mix(self, first: u32, second: u32) -> u32 {
        (first * (256 - self.part) + second * self.part) >> 8
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, Rect};

    /// White at the left, black at the right.
    fn halves(width: u32, height: u32) -> Canvas {
        let mut canvas = Canvas::new(width, height);
        canvas.clear(Color::WHITE);
        let half = width as f32 / 2.0;
        canvas.fill(Rect::new(half, 0.0, half, height as f32), 0.0, Color::BLACK);
        canvas
    }

    #[test]
    fn one_color_stays_as_it_is_to_the_edges() {
        let mut canvas = Canvas::new(101, 67);
        canvas.clear(Color::rgb(0x40_80_C0));
        let blurred = canvas.blurred(40.0);
        assert_eq!((blurred.width(), blurred.height()), (101, 67));
        assert!(
            blurred.rgba().as_chunks::<4>().0.iter().all(|pixel| *pixel == [64, 128, 192, 255])
        );
    }

    #[test]
    fn an_edge_becomes_a_slope_with_no_steps() {
        let blurred = halves(400, 64).blurred(72.0);
        let reds: Vec<i32> =
            (0..400).map(|x| i32::from(blurred.pixel(x, 30).unwrap().red)).collect();
        assert!(reds[20] > 250 && reds[380] < 5, "far from the edge, as it was");
        assert!((reds[200] - 127).abs() < 8, "half way, half of each: {}", reds[200]);
        let steepest = reds.windows(2).map(|pair| (pair[0] - pair[1]).abs()).max();
        assert!(steepest < Some(6), "no squares: {steepest:?}");
    }

    #[test]
    fn a_blur_further_reaches_further() {
        let canvas = halves(400, 64);
        let red = |radius: f32| canvas.blurred(radius).pixel(230, 30).unwrap().red;
        assert!(red(16.0) < red(48.0) && red(48.0) < red(96.0));
    }

    #[test]
    fn a_mix_goes_from_one_canvas_to_the_other() {
        let (mut white, mut black) = (Canvas::new(8, 8), Canvas::new(8, 8));
        white.clear(Color::WHITE);
        black.clear(Color::BLACK);
        let mixed = |amount: f32| {
            let mut canvas = Canvas::new(8, 8);
            canvas.copy_from(&white);
            canvas.mix(&black, amount);
            canvas.pixel(3, 3).unwrap().red
        };
        assert_eq!((mixed(0.0), mixed(1.0)), (255, 0));
        assert!((120..=130).contains(&mixed(0.5)));
    }
}
