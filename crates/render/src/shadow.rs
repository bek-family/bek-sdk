//! Soft shadows under boxes, as CSS's `box-shadow` draws them: the box's
//! shape grown, moved and blurred. The canvas keeps the last few shadows
//! blurred, for the next frame that draws the same: only their blending
//! is drawn again.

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
/// same one: the mask's size, the shape in it, its corners and the blur.
pub(crate) struct Blurred {
    key: [u32; 11],
    data: Vec<u8>,
}

impl Canvas {
    /// The shadow of a box with these corners; what is drawn after it
    /// covers it.
    pub fn shadow(&mut self, rect: Rect, corners: impl Into<Corners>, shadow: Shadow) {
        let shape = rect.outset(shadow.spread).translated(shadow.offset.0, shadow.offset.1);
        // A blur of radius r reaches r beyond the shape.
        let reach = shadow.blur.max(0.0).ceil();
        let area = shape.outset(reach + 1.0);
        let (left, top) = (area.x.floor() as i32, area.y.floor() as i32);
        let (width, height) = (area.width.ceil() as u32 + 1, area.height.ceil() as u32 + 1);
        let local = shape.translated(-left as f32, -top as f32);
        let corners: Corners = corners.into();
        // Three box blurs come close to a Gaussian; CSS's blur radius is
        // twice its standard deviation.
        let radius = (shadow.blur / 2.0).round() as usize;
        let key = key((width, height), local, corners, radius);
        let found = self.shadows.iter().position(|blurred| blurred.key == key);
        let kept = if let Some(at) = found {
            self.shadows.remove(at)
        } else {
            let Some(data) = blurred(local, corners, (width, height), radius) else {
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

/// What a blurred shadow is known by: its mask's size, the shape in it,
/// the shape's corners and the blur's radius.
fn key(size: (u32, u32), shape: Rect, corners: Corners, radius: usize) -> [u32; 11] {
    let [x, y, width, height] = [shape.x, shape.y, shape.width, shape.height].map(f32::to_bits);
    let [top_left, top_right, bottom_right, bottom_left] = corners.0.map(f32::to_bits);
    let (mask_width, mask_height) = size;
    [
        mask_width,
        mask_height,
        x,
        y,
        width,
        height,
        top_left,
        top_right,
        bottom_right,
        bottom_left,
        radius as u32,
    ]
}

/// The coverage of `shape`, a box with `corners` in a mask `size` large,
/// blurred by three box blurs of `radius`.
fn blurred(shape: Rect, corners: Corners, size: (u32, u32), radius: usize) -> Option<Vec<u8>> {
    let mut mask = Mask::new(size.0, size.1)?;
    let mut builder = PathBuilder::new();
    crate::shapes::push_rounded_rect(&mut builder, shape, corners);
    let path = builder.finish()?;
    mask.fill_path(&path, FillRule::Winding, true, Transform::identity());
    let mut data = mask.take();
    for _ in 0..3 {
        box_blur(&mut data, size.0 as usize, radius);
    }
    Some(data)
}

/// Each value replaced by the mean of those within `radius` of it, first
/// along the rows and then down the columns.
fn box_blur(data: &mut [u8], width: usize, radius: usize) {
    if radius == 0 || width == 0 {
        return;
    }
    let height = data.len() / width;
    let mut line = Vec::with_capacity(width.max(height));
    for row in data.chunks_exact_mut(width) {
        line.clear();
        line.extend_from_slice(row);
        blur_line(&line, row, radius);
    }
    let mut column = vec![0; height];
    for x in 0..width {
        line.clear();
        line.extend((0..height).map(|y| data[y * width + x]));
        blur_line(&line, &mut column, radius);
        for (y, value) in column.iter().enumerate() {
            data[y * width + x] = *value;
        }
    }
}

/// `line` blurred into `out`, by a running sum over a window `radius` to
/// each side; what lies beyond the ends counts as nothing.
fn blur_line(line: &[u8], out: &mut [u8], radius: usize) {
    let window = (2 * radius + 1) as u32;
    let mut sum: u32 = line.iter().take(radius).map(|&value| u32::from(value)).sum();
    for (index, cell) in out.iter_mut().enumerate() {
        if let Some(&entering) = line.get(index + radius) {
            sum += u32::from(entering);
        }
        *cell = ((sum + window / 2) / window) as u8;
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
    fn a_shadow_darkens_around_its_box_softly() {
        let mut canvas = Canvas::new(60, 60);
        canvas.clear(Color::WHITE);
        let shadow = Shadow { offset: (0.0, 0.0), blur: 8.0, spread: 0.0, color: Color::BLACK };
        canvas.shadow(Rect::new(20.0, 20.0, 20.0, 20.0), 0.0, shadow);
        let inside = canvas.pixel(30, 30).unwrap().red;
        let edge = canvas.pixel(20, 30).unwrap().red;
        let outside = canvas.pixel(2, 30).unwrap().red;
        assert!(inside < edge && edge < outside, "{inside} {edge} {outside}");
        assert_eq!(outside, 255);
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
