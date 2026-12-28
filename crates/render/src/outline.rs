//! An outline of lines and curves, filled with a color or drawn along with a
//! pen: a page's drawings (`svg`), whose shapes are no boxes.

use tiny_skia::{FillRule, LineCap, LineJoin, PathBuilder, Stroke};

use crate::shapes::solid;
use crate::{Canvas, Color};

/// An outline, step by step, in the canvas's pixels.
#[derive(Default)]
pub struct Outline(PathBuilder);

impl Outline {
    pub fn move_to(&mut self, (x, y): (f32, f32)) {
        self.0.move_to(x, y);
    }

    pub fn line_to(&mut self, (x, y): (f32, f32)) {
        self.0.line_to(x, y);
    }

    /// A curve by its two control points to `to`.
    pub fn curve_to(&mut self, a: (f32, f32), b: (f32, f32), to: (f32, f32)) {
        self.0.cubic_to(a.0, a.1, b.0, b.1, to.0, to.1);
    }

    pub fn close(&mut self) {
        self.0.close();
    }
}

/// The pen an outline is drawn along with: how wide it is, and whether its
/// ends and corners are round.
#[derive(Clone, Copy, Debug)]
pub struct Pen {
    pub width: f32,
    pub round: bool,
    pub color: Color,
}

impl Canvas {
    /// `outline` drawn: filled first, then along it.
    pub fn draw_outline(&mut self, outline: Outline, fill: Option<Color>, pen: Option<Pen>) {
        let Some(path) = outline.0.finish() else {
            return;
        };
        if let Some(color) = fill {
            self.fill_path(&path, &solid(color), FillRule::Winding);
        }
        let Some(Pen { width, round, color }) = pen else {
            return;
        };
        let (line_cap, line_join) = if round {
            (LineCap::Round, LineJoin::Round)
        } else {
            (LineCap::Butt, LineJoin::Miter)
        };
        let stroke = Stroke { width, line_cap, line_join, ..Stroke::default() };
        if let Some(line) = path.stroke(&stroke, 1.0) {
            self.fill_path(&line, &solid(color), FillRule::Winding);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_as_wide_as_its_pen_and_round_ends_reach_past_it() {
        for round in [false, true] {
            let mut canvas = Canvas::new(20, 20);
            canvas.clear(Color::BLACK);
            let mut outline = Outline::default();
            outline.move_to((5.0, 10.0));
            outline.line_to((15.0, 10.0));
            canvas.draw_outline(
                outline,
                None,
                Some(Pen { width: 4.0, round, color: Color::WHITE }),
            );
            assert_eq!(canvas.pixel(10, 9), Some(Color::WHITE));
            assert_eq!(canvas.pixel(10, 13), Some(Color::BLACK));
            let past = canvas.pixel(15, 10) == Some(Color::WHITE);
            assert_eq!(past, round);
        }
    }

    #[test]
    fn a_figure_is_filled_within_its_curves() {
        let mut canvas = Canvas::new(20, 20);
        canvas.clear(Color::BLACK);
        let mut outline = Outline::default();
        outline.move_to((2.0, 18.0));
        outline.curve_to((2.0, 0.0), (18.0, 0.0), (18.0, 18.0));
        outline.close();
        canvas.draw_outline(outline, Some(Color::WHITE), None);
        assert_eq!(canvas.pixel(10, 12), Some(Color::WHITE));
        assert_eq!(canvas.pixel(3, 3), Some(Color::BLACK));
    }
}
