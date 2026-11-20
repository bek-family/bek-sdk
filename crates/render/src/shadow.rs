//! Soft shadows under boxes, as CSS's `box-shadow` draws them: the box's
//! shape grown, moved and blurred.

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
        let Some(mut mask) = Mask::new(width, height) else {
            return;
        };
        let mut builder = PathBuilder::new();
        let local = shape.translated(-left as f32, -top as f32);
        crate::shapes::push_rounded_rect(&mut builder, local, corners.into());
        let Some(path) = builder.finish() else {
            return;
        };
        mask.fill_path(&path, FillRule::Winding, true, Transform::identity());
        // Three box blurs come close to a Gaussian; CSS's blur radius is
        // twice its standard deviation.
        let radius = (shadow.blur / 2.0).round() as usize;
        for _ in 0..3 {
            box_blur(mask.data_mut(), width as usize, radius);
        }
        let coverage = Coverage { data: mask.data(), width, height };
        blend_mask(self, &coverage, left, top, shadow.color);
    }
}

/// Each value replaced by the mean of those within `radius` of it, first
/// along the rows and then down the columns.
fn box_blur(data: &mut [u8], width: usize, radius: usize) {
    if radius == 0 {
        return;
    }
    let mut line = Vec::new();
    for row in data.chunks_exact_mut(width) {
        blur_line(row.iter_mut(), &mut line, radius);
    }
    for column in 0..width {
        blur_line(data.iter_mut().skip(column).step_by(width), &mut line, radius);
    }
}

/// One line blurred in place, by a running sum over a window `radius` to
/// each side; what lies beyond the ends counts as nothing.
fn blur_line<'a>(values: impl Iterator<Item = &'a mut u8>, line: &mut Vec<u8>, radius: usize) {
    let mut cells: Vec<&mut u8> = values.collect();
    line.clear();
    line.extend(cells.iter().map(|cell| **cell));
    let window = (2 * radius + 1) as u32;
    let mut sum: u32 = line.iter().take(radius).map(|&value| u32::from(value)).sum();
    for (index, cell) in cells.iter_mut().enumerate() {
        if let Some(&entering) = line.get(index + radius) {
            sum += u32::from(entering);
        }
        **cell = ((sum + window / 2) / window) as u8;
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
        blur_line(row.iter_mut(), &mut Vec::new(), 1);
        assert_eq!(row, [0, 0, 0, 30, 30, 30, 0, 0, 0]);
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
}
