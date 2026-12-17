//! A whole screen as a card that moves: an app's opening and going, frame
//! by frame, which must each be worked out in a few milliseconds. What is
//! general is `bitmap`'s; this is one opaque picture, stretched, seen
//! through one rounded box, over an opaque canvas.

use crate::{Canvas, Rect, bands};

/// How much of 256 a part of 1 is.
const WHOLE: u32 = 256;

/// Where a pixel of the canvas falls in a picture: the pixel before it, and
/// how much of the next it takes, of 256.
#[derive(Clone, Copy)]
struct Place {
    first: usize,
    part: u32,
}

impl Canvas {
    /// `picture`, opaque, stretched over `face`, where `card`, a box with
    /// corners of `radius`, shows it; `opacity` of it (0 to 1). Whatever
    /// the clip.
    pub fn draw_card(
        &mut self,
        picture: &Canvas,
        face: Rect,
        (card, radius): (Rect, f32),
        opacity: f32,
    ) {
        let card = card.intersection(&self.bounds());
        if card.is_empty() || face.is_empty() {
            return;
        }
        let (left, right) = (card.x.floor() as usize, card.right().ceil() as usize);
        let (top, bottom) = (card.y.floor() as usize, card.bottom().ceil() as usize);
        let across = picture.width() as f32 / face.width;
        let columns: Vec<Place> =
            (left..right).map(|x| place(x, face.x, across, picture.width())).collect();
        let down = picture.height() as f32 / face.height;
        let stride = self.width() as usize * 4;
        let (source, source_stride) = (picture.rgba(), picture.width() as usize * 4);
        let opacity = opacity.clamp(0.0, 1.0);
        bands::each(&mut self.rgba_mut()[top * stride..bottom * stride], stride, |first, rows| {
            let mut mixed = vec![0u8; source_stride];
            for (index, row) in rows.chunks_exact_mut(stride).enumerate() {
                let y = top + first + index;
                let at = place(y, face.y, down, picture.height());
                let above = &source[at.first * source_stride..][..source_stride];
                let next = (at.first + 1).min(picture.height() as usize - 1);
                let below = &source[next * source_stride..][..source_stride];
                mix_rows(&mut mixed, above, below, at.part);
                let span = Span::of(y, card, radius);
                for (x, (pixel, column)) in row[left * 4..right * 4]
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(&columns)
                    .enumerate()
                {
                    let covered = span.covers(left + x) * opacity;
                    if covered > 0.0 {
                        put(pixel, taken(&mixed, *column), covered);
                    }
                }
            }
        });
    }

    /// `layer`, as wide as this canvas and transparent where it has nothing,
    /// laid over it `down` rows from where it is (up, when negative): what
    /// moves over the screen, worked out once. Whatever the clip.
    ///
    /// # Panics
    ///
    /// When the widths differ.
    pub fn lay(&mut self, layer: &Canvas, down: i32) {
        assert_eq!(self.width(), layer.width(), "a layer is as wide as what it is laid over");
        let stride = self.width() as usize * 4;
        let from = down.max(0) as usize;
        let until = (layer.height() as i32 + down).clamp(0, self.height() as i32) as usize;
        if from >= until {
            return;
        }
        let source = layer.rgba();
        bands::each(&mut self.rgba_mut()[from * stride..until * stride], stride, |first, rows| {
            for (index, row) in rows.chunks_exact_mut(stride).enumerate() {
                let y = (from + first + index) as i32 - down;
                let over = &source[y as usize * stride..][..stride];
                for (under, over) in
                    row.as_chunks_mut::<4>().0.iter_mut().zip(over.as_chunks::<4>().0)
                {
                    let through = 255 - u16::from(over[3]);
                    for (under, over) in under.iter_mut().zip(over) {
                        let left = (u16::from(*under) * through + 127) / 255;
                        *under = over.saturating_add(left as u8);
                    }
                }
            }
        });
    }

    /// The picture as small as `size`, each of its pixels the mean of those
    /// it stands for: smaller than half, stretching would skip some.
    ///
    /// # Panics
    ///
    /// When either side is 0.
    #[must_use]
    pub fn shrunk(&self, size: (u32, u32)) -> Canvas {
        let mut small = Canvas::new(size.0, size.1);
        let (width, height) = (self.width() as usize, self.height() as usize);
        let span = |index: usize, count: usize, of: usize| {
            let from = index * of / count;
            from..((index + 1) * of / count).max(from + 1).min(of)
        };
        let (out_width, out_height) = (size.0 as usize, size.1 as usize);
        let source = self.rgba();
        for (y, row) in small.rgba_mut().chunks_exact_mut(out_width * 4).enumerate() {
            let rows = span(y, out_height, height);
            for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let columns = span(x, out_width, width);
                let mut sums = [0u32; 4];
                for row in rows.clone() {
                    let cells = &source[(row * width + columns.start) * 4..][..columns.len() * 4];
                    for cell in cells.as_chunks::<4>().0 {
                        for (sum, channel) in sums.iter_mut().zip(cell) {
                            *sum += u32::from(*channel);
                        }
                    }
                }
                let count = (rows.len() * columns.len()) as u32;
                *pixel = sums.map(|sum| ((sum + count / 2) / count) as u8);
            }
        }
        small
    }
}

/// Where the canvas's pixel `at` falls in a picture of `count` pixels that
/// begins at `start` and is `step` of its pixels a pixel of the canvas.
fn place(at: usize, start: f32, step: f32, count: u32) -> Place {
    let last = count as f32 - 1.0;
    let place = ((at as f32 + 0.5 - start) * step - 0.5).clamp(0.0, last);
    let first = place as usize;
    Place { first, part: ((place - first as f32) * WHOLE as f32) as u32 }
}

/// Two rows mixed, `part` of 256 the second.
fn mix_rows(mixed: &mut [u8], above: &[u8], below: &[u8], part: u32) {
    if part == 0 {
        return mixed.copy_from_slice(above);
    }
    let (below_part, above_part) = (part as u16, (WHOLE - part) as u16);
    for (mixed, (above, below)) in mixed.iter_mut().zip(above.iter().zip(below)) {
        *mixed = ((u16::from(*above) * above_part + u16::from(*below) * below_part) >> 8) as u8;
    }
}

/// The pixel of a row at a place between two, worked out two channels at a
/// time.
fn taken(row: &[u8], place: Place) -> [u8; 4] {
    const PAIR: u32 = 0x00FF_00FF;
    let pixels = row.as_chunks::<4>().0;
    let first = u32::from_le_bytes(pixels[place.first]);
    let next = u32::from_le_bytes(pixels[(place.first + 1).min(pixels.len() - 1)]);
    let (a, b) = (WHOLE - place.part, place.part);
    let low = (((first & PAIR) * a + (next & PAIR) * b) >> 8) & PAIR;
    let high = (((first >> 8) & PAIR) * a + ((next >> 8) & PAIR) * b) & !PAIR;
    (low | high).to_le_bytes()
}

/// A pixel over another, `covered` of it.
fn put(under: &mut [u8; 4], over: [u8; 4], covered: f32) {
    if covered >= 1.0 {
        *under = over;
        return;
    }
    let part = (covered * WHOLE as f32) as u32;
    for (under, over) in under.iter_mut().zip(over) {
        *under = ((u32::from(*under) * (WHOLE - part) + u32::from(over) * part) >> 8) as u8;
    }
}

/// What of a row a rounded box covers: from where to where, to parts of a
/// pixel, and how much of the row's height.
struct Span {
    left: f32,
    right: f32,
    tall: f32,
}

impl Span {
    fn of(y: usize, card: Rect, radius: f32) -> Self {
        let middle = y as f32 + 0.5;
        let radius = radius.min(card.width / 2.0).min(card.height / 2.0);
        // How far into a corner's height the row is.
        let into = (card.y + radius - middle).max(middle - (card.bottom() - radius)).max(0.0);
        let inset = radius - (radius * radius - into.min(radius).powi(2)).max(0.0).sqrt();
        let tall = (card.bottom().min(y as f32 + 1.0) - card.y.max(y as f32)).clamp(0.0, 1.0);
        Self { left: card.x + inset, right: card.right() - inset, tall }
    }

    /// How much of the pixel `x` it covers, 0 to 1.
    fn covers(&self, x: usize) -> f32 {
        let x = x as f32;
        ((self.right.min(x + 1.0) - self.left.max(x)).clamp(0.0, 1.0)) * self.tall
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Color;

    fn plain(width: u32, height: u32, color: Color) -> Canvas {
        let mut canvas = Canvas::new(width, height);
        canvas.clear(color);
        canvas
    }

    #[test]
    fn a_card_shows_its_picture_within_its_round_corners_only() {
        let mut canvas = plain(100, 100, Color::BLACK);
        let picture = plain(50, 50, Color::WHITE);
        let card = Rect::new(20.0, 20.0, 60.0, 60.0);
        canvas.draw_card(&picture, card, (card, 20.0), 1.0);
        assert_eq!(canvas.pixel(50, 50), Some(Color::WHITE));
        assert_eq!(canvas.pixel(50, 20), Some(Color::WHITE), "its top side");
        for corner in [(20, 20), (79, 20), (20, 79), (79, 79), (19, 50), (80, 50)] {
            assert_eq!(canvas.pixel(corner.0, corner.1), Some(Color::BLACK), "{corner:?}");
        }
    }

    #[test]
    fn a_picture_its_own_size_is_drawn_as_it_is() {
        let mut picture = Canvas::new(64, 48);
        picture.shade_each(|x, y| Color::rgb((x * 3) << 16 | (y * 5) << 8 | (x + y)));
        let mut canvas = plain(64, 48, Color::BLACK);
        let whole = canvas.bounds();
        canvas.draw_card(&picture, whole, (whole, 0.0), 1.0);
        assert_eq!(canvas.rgba(), picture.rgba());
    }

    #[test]
    fn a_fading_card_lets_through_what_is_under_it() {
        let mut canvas = plain(40, 40, Color::BLACK);
        let picture = plain(40, 40, Color::WHITE);
        let whole = canvas.bounds();
        canvas.draw_card(&picture, whole, (whole, 0.0), 0.5);
        let middle = canvas.pixel(20, 20).unwrap().red;
        assert!((120..=135).contains(&middle), "{middle}");
    }

    #[test]
    fn a_layer_covers_where_it_has_something_as_far_down_as_it_is_moved() {
        let mut layer = Canvas::new(8, 8);
        layer.fill(Rect::new(2.0, 0.0, 4.0, 4.0), 0.0, Color::argb(0x80_FF_FF_FF));
        let mut canvas = plain(8, 8, Color::BLACK);
        canvas.lay(&layer, 3);
        assert_eq!(canvas.pixel(3, 2), Some(Color::BLACK));
        assert_eq!(canvas.pixel(3, 3).map(|color| color.red), Some(0x80));
        assert_eq!(canvas.pixel(0, 4), Some(Color::BLACK));
        let mut up = plain(8, 8, Color::BLACK);
        up.lay(&layer, -2);
        assert_eq!(up.pixel(3, 1).map(|color| color.red), Some(0x80));
        assert_eq!(up.pixel(3, 2), Some(Color::BLACK));
        up.lay(&layer, -9);
        up.lay(&layer, 9);
    }

    #[test]
    fn a_shrunk_picture_is_the_mean_of_what_it_stands_for() {
        let mut lines = Canvas::new(64, 64);
        lines.shade_each(|x, _| if x % 2 == 0 { Color::WHITE } else { Color::BLACK });
        let small = lines.shrunk((16, 8));
        assert_eq!((small.width(), small.height()), (16, 8));
        assert!(small.rgba().as_chunks::<4>().0.iter().all(|pixel| pixel[0] == 128));
    }
}
