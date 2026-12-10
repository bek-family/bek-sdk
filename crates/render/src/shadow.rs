//! Soft shadows under boxes, as CSS's `box-shadow` draws them: the box's
//! shape grown, moved and blurred, and drawn only outside the box — inside
//! it is the box's own, so a clear box shows what is under it, not its
//! shadow. The canvas keeps the last few shadows blurred, for the next
//! frame that draws the same: only their blending is drawn again.

use tiny_skia::{FillRule, Mask, PathBuilder, Transform};

use crate::blend::{Mask as Coverage, blend_mask};
use crate::shapes::Corners;
use crate::{Canvas, Color, Rect};

/// A shadow, as CSS gives it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    /// How far it is moved from its box.
    pub offset: (f32, f32),
    /// How soft its edge is: CSS's blur radius.
    pub blur: f32,
    /// How much larger than its box it is.
    pub spread: f32,
    pub color: Color,
}

/// The blurred shadows kept: as many as a frame draws again in the next
/// (a sheet's card, the notifications'), newest last.
const KEPT: usize = 8;

/// A shadow's coverage, blurred, kept for the next frame that draws the
/// same one: the mask's size, the shape in it, the box, their corners and
/// the blur.
pub(crate) struct Blurred {
    key: [u32; 15],
    data: Vec<u8>,
}

impl Canvas {
    /// The shadow of a box with these corners, outside it; what is drawn
    /// after it covers it.
    pub fn shadow(&mut self, rect: Rect, corners: impl Into<Corners>, shadow: Shadow) {
        let shape = rect.outset(shadow.spread).translated(shadow.offset.0, shadow.offset.1);
        // A blur of radius r reaches r beyond the shape.
        let reach = shadow.blur.max(0.0).ceil();
        let area = shape.outset(reach + 1.0);
        let (left, top) = (area.x.floor() as i32, area.y.floor() as i32);
        let (width, height) = (area.width.ceil() as u32 + 1, area.height.ceil() as u32 + 1);
        let local = shape.translated(-left as f32, -top as f32);
        let inner = rect.translated(-left as f32, -top as f32);
        let corners: Corners = corners.into();
        // Three box blurs come close to a Gaussian; CSS's blur radius is
        // twice its standard deviation.
        let radius = (shadow.blur / 2.0).round() as usize;
        let key = key((width, height), [local, inner], corners, radius);
        let found = self.shadows.iter().position(|blurred| blurred.key == key);
        let kept = if let Some(at) = found {
            self.shadows.remove(at)
        } else {
            let Some(data) = blurred([local, inner], corners, (width, height), radius) else {
                return;
            };
            Blurred { key, data }
        };
        let coverage = Coverage { data: &kept.data, width, height };
        blend_mask(self, &coverage, left, top, shadow.color);
        if self.shadows.len() == KEPT {
            self.shadows.remove(0);
        }
        self.shadows.push(kept);
    }
}

/// What a blurred shadow is known by: its mask's size, the shape and the
/// box in it, their corners and the blur's radius.
fn key(size: (u32, u32), [shape, inner]: [Rect; 2], corners: Corners, radius: usize) -> [u32; 15] {
    let [x, y, width, height] = [shape.x, shape.y, shape.width, shape.height].map(f32::to_bits);
    let [box_x, box_y, box_width, box_height] =
        [inner.x, inner.y, inner.width, inner.height].map(f32::to_bits);
    let [top_left, top_right, bottom_right, bottom_left] = corners.0.map(f32::to_bits);
    let (mask_width, mask_height) = size;
    [
        mask_width,
        mask_height,
        x,
        y,
        width,
        height,
        box_x,
        box_y,
        box_width,
        box_height,
        top_left,
        top_right,
        bottom_right,
        bottom_left,
        radius as u32,
    ]
}

/// The coverage of `shape`, a box with `corners` in a mask `size` large,
/// blurred by three box blurs of `radius`, less the box `inner` (as large
/// as the shape less its spread, where the shadow's box is).
fn blurred(
    [shape, inner]: [Rect; 2],
    corners: Corners,
    size: (u32, u32),
    radius: usize,
) -> Option<Vec<u8>> {
    let mut data = coverage(shape, corners, size)?;
    for _ in 0..3 {
        box_blur(&mut data, size.0 as usize, radius);
    }
    let inside = coverage(inner, corners, size)?;
    for (value, covered) in data.iter_mut().zip(inside) {
        *value = (u16::from(*value) * u16::from(255 - covered) / 255) as u8;
    }
    Some(data)
}

/// How much of each pixel of a mask `size` large a box with `corners`
/// covers.
fn coverage(shape: Rect, corners: Corners, size: (u32, u32)) -> Option<Vec<u8>> {
    let mut mask = Mask::new(size.0, size.1)?;
    let mut builder = PathBuilder::new();
    crate::shapes::push_rounded_rect(&mut builder, shape, corners);
    let path = builder.finish()?;
    mask.fill_path(&path, FillRule::Winding, true, Transform::identity());
    Some(mask.take())
}

/// Each value replaced by the mean of those within `radius` of it, first
/// along the rows and then down the columns.
fn box_blur(data: &mut [u8], width: usize, radius: usize) {
    if radius == 0 || width == 0 {
        return;
    }
    let mut line = Vec::with_capacity(width);
    for row in data.chunks_exact_mut(width) {
        line.clear();
        line.extend_from_slice(row);
        blur_line(&line, row, radius);
    }
    blur_columns(data, width, radius);
}

/// Each column blurred as `blur_line` blurs a line, its running sums kept
/// for a whole row at a time, a row after another.
fn blur_columns(data: &mut [u8], width: usize, radius: usize) {
    let source = data.to_vec();
    let rows: Vec<&[u8]> = source.chunks_exact(width).collect();
    let mean = Mean::of(radius);
    let mut sums = vec![0u32; width];
    for row in rows.iter().take(radius) {
        sums.iter_mut().zip(*row).for_each(|(sum, &value)| *sum += u32::from(value));
    }
    for (index, out) in data.chunks_exact_mut(width).enumerate() {
        if let Some(entering) = rows.get(index + radius) {
            sums.iter_mut().zip(*entering).for_each(|(sum, &value)| *sum += u32::from(value));
        }
        for (cell, sum) in out.iter_mut().zip(&sums) {
            *cell = mean.of_sum(*sum);
        }
        if let Some(leaving) = index.checked_sub(radius) {
            sums.iter_mut().zip(rows[leaving]).for_each(|(sum, &value)| *sum -= u32::from(value));
        }
    }
}

/// The mean of a window of values, rounded, from their sum: the division
/// by the window's size done as a multiplication and a shift, which give
/// the same quotient for any sum of up to 2^20 (Granlund and Montgomery),
/// that is for windows up to 4103 values of a byte each.
#[derive(Clone, Copy)]
struct Mean {
    window: u32,
    multiplier: u64,
    shift: u32,
}

impl Mean {
    /// Exact for numerators below this.
    const BELOW: u32 = 1 << 20;

    fn of(radius: usize) -> Self {
        let window = (2 * radius + 1) as u32;
        let shift = 20 + window.next_power_of_two().trailing_zeros();
        let multiplier = (1u64 << shift).div_ceil(u64::from(window));
        Self { window, multiplier, shift }
    }

    /// `sum` divided by the window's size, rounded to the nearest.
    fn of_sum(self, sum: u32) -> u8 {
        let rounded = sum + self.window / 2;
        let mean = if rounded < Self::BELOW {
            ((u64::from(rounded) * self.multiplier) >> self.shift) as u32
        } else {
            rounded / self.window
        };
        mean as u8
    }
}

/// `line` blurred into `out`, by a running sum over a window `radius` to
/// each side; what lies beyond the ends counts as nothing.
fn blur_line(line: &[u8], out: &mut [u8], radius: usize) {
    let mean = Mean::of(radius);
    let mut sum: u32 = line.iter().take(radius).map(|&value| u32::from(value)).sum();
    for (index, cell) in out.iter_mut().enumerate() {
        if let Some(&entering) = line.get(index + radius) {
            sum += u32::from(entering);
        }
        *cell = mean.of_sum(sum);
        if let Some(leaving) = index.checked_sub(radius) {
            sum -= u32::from(line[leaving]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blur_spreads_a_dot_and_keeps_its_weight() {
        let mut row = vec![0u8; 9];
        row[4] = 90;
        let mut out = vec![0u8; 9];
        blur_line(&row, &mut out, 1);
        assert_eq!(out, [0, 0, 0, 30, 30, 30, 0, 0, 0]);
    }

    #[test]
    fn a_mean_is_the_division_it_stands_for() {
        for radius in (0..80).chain([200, 1000, 2051]) {
            let mean = Mean::of(radius);
            let window = mean.window;
            for sum in (0..=255 * window).step_by(if radius > 80 { 97 } else { 1 }) {
                assert_eq!(mean.of_sum(sum), ((sum + window / 2) / window) as u8, "{sum}/{window}");
            }
        }
    }

    #[test]
    fn the_columns_are_blurred_as_a_line_is() {
        let (width, height) = (3, 7);
        let mut data: Vec<u8> = (0..width * height).map(|value| (value * 37 % 251) as u8).collect();
        let column: Vec<u8> = (0..height).map(|y| data[y * width + 1]).collect();
        let mut expected = vec![0; height];
        blur_line(&column, &mut expected, 2);
        blur_columns(&mut data, width, 2);
        let blurred: Vec<u8> = (0..height).map(|y| data[y * width + 1]).collect();
        assert_eq!(blurred, expected);
    }

    #[test]
    fn a_shadow_darkens_around_its_box_softly_and_not_under_it() {
        let mut canvas = Canvas::new(60, 60);
        canvas.clear(Color::WHITE);
        let shadow = Shadow { offset: (0.0, 0.0), blur: 8.0, spread: 0.0, color: Color::BLACK };
        canvas.shadow(Rect::new(20.0, 20.0, 20.0, 20.0), 0.0, shadow);
        let inside = canvas.pixel(30, 30).unwrap().red;
        let edge = canvas.pixel(19, 30).unwrap().red;
        let near = canvas.pixel(14, 30).unwrap().red;
        let outside = canvas.pixel(2, 30).unwrap().red;
        assert!(edge < near && near < outside, "{edge} {near} {outside}");
        assert_eq!((inside, outside), (255, 255), "the box's own, and beyond the blur");
    }

    #[test]
    fn a_ring_of_spread_around_a_clear_box_leaves_the_box_clear() {
        let mut canvas = Canvas::new(40, 40);
        canvas.clear(Color::WHITE);
        let blue = Color::rgb(0x1A_73_E8);
        let ring = Shadow { offset: (0.0, 0.0), blur: 0.0, spread: 2.0, color: blue };
        canvas.shadow(Rect::new(10.0, 10.0, 20.0, 20.0), 4.0, ring);
        assert_eq!(canvas.pixel(20, 20), Some(Color::WHITE), "inside");
        assert_eq!(canvas.pixel(20, 9), Some(blue), "the ring");
        assert_eq!(canvas.pixel(20, 6), Some(Color::WHITE), "beyond it");
    }

    #[test]
    fn a_shadow_drawn_again_is_blurred_once_and_the_same() {
        let mut canvas = Canvas::new(60, 60);
        let shadow = Shadow { offset: (0.0, 2.0), blur: 8.0, spread: 0.0, color: Color::BLACK };
        let rect = Rect::new(20.5, 20.0, 20.0, 20.0);
        canvas.clear(Color::WHITE);
        canvas.shadow(rect, 4.0, shadow);
        let first = canvas.rgba().to_vec();
        canvas.clear(Color::WHITE);
        canvas.shadow(rect, 4.0, shadow);
        assert_eq!(canvas.rgba(), first.as_slice());
        assert_eq!(canvas.shadows.len(), 1, "kept, not blurred again");
        canvas.shadow(rect.translated(0.25, 0.0), 4.0, shadow);
        assert_eq!(canvas.shadows.len(), 2, "moved by a fraction of a pixel, it is another");
    }
}
