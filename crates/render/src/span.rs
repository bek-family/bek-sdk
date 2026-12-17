//! What of a row of pixels a rounded box covers, worked out from its sides:
//! for what is drawn over a whole screen, frame after frame, row by row.

use std::ops::Range;

use crate::{Corners, Rect};

/// From where to where in a row a box covers it, to parts of a pixel, and
/// how much of the row's height.
pub(crate) struct Span {
    left: f32,
    right: f32,
    tall: f32,
}

impl Span {
    /// Of the box `rect` with `corners` in the row `y`.
    pub fn of(y: usize, rect: Rect, corners: Corners) -> Self {
        let middle = y as f32 + 0.5;
        let [top_left, top_right, bottom_right, bottom_left] = corners.fitted(rect).0;
        // How far in a side with these two corners begins in the row.
        let inset = |top: f32, bottom: f32| {
            let above = (top, rect.y + top - middle);
            let below = (bottom, middle - (rect.bottom() - bottom));
            let (radius, into) = if above.1 > 0.0 { above } else { below };
            if into <= 0.0 {
                return 0.0;
            }
            radius - (radius * radius - into.min(radius).powi(2)).max(0.0).sqrt()
        };
        let left = rect.x + inset(top_left, bottom_left);
        let right = rect.right() - inset(top_right, bottom_right);
        let tall = rect.bottom().min(y as f32 + 1.0) - rect.y.max(y as f32);
        Self { left, right, tall: tall.clamp(0.0, 1.0) }
    }

    /// Whether it covers none of the row.
    pub fn is_empty(&self) -> bool {
        self.tall <= 0.0 || self.right <= self.left
    }

    /// The pixels it covers any of.
    pub fn touched(&self) -> Range<usize> {
        if self.is_empty() {
            return 0..0;
        }
        self.left.floor().max(0.0) as usize..self.right.ceil().max(0.0) as usize
    }

    /// The pixels it covers whole.
    pub fn solid(&self) -> Range<usize> {
        let whole = self.left.ceil().max(0.0) as usize..self.right.floor().max(0.0) as usize;
        if self.tall < 1.0 || whole.is_empty() { 0..0 } else { whole }
    }

    /// How much of the pixel `x` it covers, 0 to 1.
    pub fn covers(&self, x: usize) -> f32 {
        let x = x as f32;
        ((self.right.min(x + 1.0) - self.left.max(x)).clamp(0.0, 1.0)) * self.tall
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_corner_is_as_round_as_it_is_said_to_be() {
        let rect = Rect::new(10.0, 20.0, 40.0, 30.0);
        let corners = Corners([0.0, 8.0, 12.0, 4.0]);
        let first = Span::of(20, rect, corners);
        assert_eq!(first.solid().start, 10, "the first corner is square");
        assert!(first.solid().end < 48 && first.solid().end > 42);
        let last = Span::of(49, rect, corners);
        assert!(last.solid().start > 10 && last.solid().start < 14);
        assert!(last.solid().end < 45);
        assert_eq!(Span::of(33, rect, corners).solid(), 10..50, "between them its sides are");
        assert!(Span::of(50, rect, corners).is_empty() && Span::of(19, rect, corners).is_empty());
    }

    #[test]
    fn a_pixel_a_side_crosses_is_covered_in_part() {
        let span = Span::of(3, Rect::new(1.25, 3.5, 4.0, 4.0), Corners::default());
        assert!((span.covers(1) - 0.375).abs() < 0.001);
        assert!((span.covers(3) - 0.5).abs() < 0.001, "half of the row's height");
        assert_eq!(span.touched(), 1..6);
        assert!(span.solid().is_empty());
    }
}
