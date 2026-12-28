//! Shapes filled on the canvas, smoothed at their edges: boxes with
//! rounded corners, filled with a color or a gradient, rings around them,
//! circles and polygons.

use tiny_skia::{
    FillRule, GradientStop, LinearGradient, Paint, Path, PathBuilder, Point, SpreadMode, Transform,
};

use crate::{Canvas, Color, Rect};

/// How far a quarter circle's control points are from its ends, of its
/// radius, for a cubic Bézier.
const KAPPA: f32 = 0.552_284_8;

/// A box's corner radii: top-left, top-right, bottom-right, bottom-left.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Corners(pub [f32; 4]);

impl Corners {
    /// Every corner rounded alike.
    #[must_use]
    pub const fn all(radius: f32) -> Self {
        Self([radius; 4])
    }

    /// Each radius at most half the box's shorter side, and not negative.
    pub(crate) fn fitted(self, rect: Rect) -> Self {
        let most = rect.width.min(rect.height) / 2.0;
        Self(self.0.map(|radius| radius.max(0.0).min(most)))
    }

    /// The corners of a box `amount` inside this one, each smaller by it.
    fn inset(self, amount: f32) -> Self {
        Self(self.0.map(|radius| (radius - amount).max(0.0)))
    }
}

impl From<f32> for Corners {
    fn from(radius: f32) -> Self {
        Self::all(radius)
    }
}

/// A linear gradient, as CSS's `linear-gradient`.
#[derive(Clone, Debug, PartialEq)]
pub struct Gradient {
    /// The direction, as CSS gives it: 0° points up, 90° right.
    pub angle: f32,
    /// Each color, and where along the line it is, 0 to 1.
    pub stops: Vec<(f32, Color)>,
}

impl Gradient {
    /// From `top` at the top to `bottom` at the bottom.
    #[must_use]
    pub fn vertical(top: Color, bottom: Color) -> Self {
        Self { angle: 180.0, stops: vec![(0.0, top), (1.0, bottom)] }
    }
}

impl Canvas {
    /// A box filled with a color, its corners rounded: the rows between its
    /// corners as they are, the rest smoothed.
    pub fn fill(&mut self, rect: Rect, corners: impl Into<Corners>, color: Color) {
        let corners = corners.into();
        let straight = !self.clip_is_rounded();
        if straight && color.alpha < 255 && corners == Corners::default() {
            return self.ink(color, &[(rect, corners)]);
        }
        let plain = straight && color.alpha == 255;
        let mut builder = PathBuilder::new();
        push_rounded_rect(&mut builder, rect, corners);
        let Some(path) = builder.finish() else {
            return;
        };
        let Some(middle) = middle(rect, corners).filter(|_| plain) else {
            return self.fill_box(&path, &solid(color), FillRule::Winding, (rect, corners));
        };
        self.fill_ends(&path, &solid(color), FillRule::Winding, (rect, Some(middle)));
        self.fill_rows(middle, color);
    }

    /// The outline `path` of a box with rounded corners, or of a ring in it,
    /// filled.
    fn fill_box(
        &mut self,
        path: &Path,
        paint: &Paint<'_>,
        rule: FillRule,
        (rect, corners): (Rect, Corners),
    ) {
        let middle = middle(rect, corners);
        self.fill_ends(path, paint, rule, (rect, middle));
        if let Some(middle) = middle {
            self.fill_middle(path, paint, rule, middle);
        }
    }

    /// The outline of a box with rounded corners, `path`, filled above and
    /// below its `middle`, where it is curved; or all of it, if it has none.
    fn fill_ends(
        &mut self,
        path: &Path,
        paint: &Paint<'_>,
        rule: FillRule,
        (rect, middle): (Rect, Option<Rect>),
    ) {
        let Some(middle) = middle else {
            return self.fill_path(path, paint, rule);
        };
        for (top, bottom) in [(rect.y.floor(), middle.y), (middle.bottom(), rect.bottom().ceil())] {
            let row = |at: f32| (at.max(0.0) as usize).min(self.height() as usize);
            let rows = row(top)..row(bottom);
            self.fill_path_in(path, paint, rule, (rect, rows));
        }
    }

    /// The same filled in the rows of its `middle`, where its sides are
    /// straight: as much of them as the clip lets be seen.
    fn fill_middle(&mut self, path: &Path, paint: &Paint<'_>, rule: FillRule, middle: Rect) {
        self.push_clip(Rect::new(middle.x - 1.0, middle.y, middle.width + 2.0, middle.height));
        let (_, rows) = self.pixels_in(self.clip_rect());
        self.fill_path_in(path, paint, rule, (middle, rows));
        self.pop_clip();
    }

    /// A box filled with a gradient, its corners rounded.
    pub fn fill_gradient(&mut self, rect: Rect, corners: impl Into<Corners>, gradient: &Gradient) {
        let Some(paint) = gradient_paint(rect, gradient) else {
            if let Some(&(_, color)) = gradient.stops.first() {
                self.fill(rect, corners, color);
            }
            return;
        };
        let corners = corners.into();
        let mut builder = PathBuilder::new();
        push_rounded_rect(&mut builder, rect, corners);
        if let Some(path) = builder.finish() {
            self.fill_box(&path, &paint, FillRule::Winding, (rect, corners));
        }
    }

    /// A ring `width` wide just inside the box's edge: a border.
    pub fn stroke_inside(
        &mut self,
        rect: Rect,
        corners: impl Into<Corners>,
        width: f32,
        color: Color,
    ) {
        let corners = corners.into().fitted(rect);
        let mut builder = PathBuilder::new();
        push_rounded_rect(&mut builder, rect, corners);
        push_rounded_rect(&mut builder, rect.outset(-width), corners.inset(width));
        if let Some(path) = builder.finish() {
            self.fill_box(&path, &solid(color), FillRule::EvenOdd, (rect, corners));
        }
    }

    /// A circle filled with a color.
    pub fn fill_circle(&mut self, center: (f32, f32), radius: f32, color: Color) {
        let rect = Rect::centered(center.0, center.1, radius * 2.0);
        self.fill(rect, radius, color);
    }

    /// The polygon through `points` filled with a color.
    pub fn fill_polygon(&mut self, points: &[(f32, f32)], color: Color) {
        if let Some(path) = polygon(points) {
            self.fill_path(&path, &solid(color), FillRule::Winding);
        }
    }
}

/// The whole rows of `rect` between its rounded corners, when there are
/// enough for filling them apart to be worth it.
fn middle(rect: Rect, corners: Corners) -> Option<Rect> {
    const WORTH: f32 = 4.0;
    let [top_left, top_right, bottom_right, bottom_left] = corners.fitted(rect).0;
    let top = (rect.y + top_left.max(top_right)).ceil();
    let bottom = (rect.bottom() - bottom_left.max(bottom_right)).floor();
    let wide = rect.width >= WORTH && bottom - top >= WORTH;
    wide.then(|| Rect::new(rect.x, top, rect.width, bottom - top))
}

pub(crate) fn solid(color: Color) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(color.to_skia());
    paint.anti_alias = true;
    paint
}

/// The paint of a gradient across `rect`; `None` when it has fewer than two
/// stops or no length.
fn gradient_paint(rect: Rect, gradient: &Gradient) -> Option<Paint<'static>> {
    if gradient.stops.len() < 2 {
        return None;
    }
    // CSS's gradient line: through the box's middle at the angle, long
    // enough that its ends' perpendiculars touch the box's corners.
    let (sin, cos) = gradient.angle.to_radians().sin_cos();
    let half = f32::midpoint(rect.width * sin.abs(), rect.height * cos.abs());
    let (middle_x, middle_y) = (rect.center_x(), rect.center_y());
    let start = Point::from_xy(middle_x - sin * half, middle_y + cos * half);
    let end = Point::from_xy(middle_x + sin * half, middle_y - cos * half);
    let stops = blended(&gradient.stops);
    let stops = stops.map(|(at, color)| GradientStop::new(at, color.to_skia())).collect();
    let shader = LinearGradient::new(start, end, stops, SpreadMode::Pad, Transform::identity())?;
    Some(Paint { shader, anti_alias: true, ..Paint::default() })
}

/// `stops` as CSS blends them: a wholly clear one (`transparent`) has no
/// color of its own, so it takes that of the stop beside it, and on each
/// side its own; else a fade to it would pass through grey.
fn blended(stops: &[(f32, Color)]) -> impl Iterator<Item = (f32, Color)> {
    let beside = |at: Option<usize>| at.and_then(|at| stops.get(at)).map(|&(_, color)| color);
    (0..stops.len()).flat_map(move |index| {
        let (at, color) = stops[index];
        let sides = if color.alpha == 0 {
            let before = beside(index.checked_sub(1));
            let after = beside(Some(index + 1));
            [before, after].map(|side| side.map(|side| side.with_alpha(0)))
        } else {
            [Some(color), None]
        };
        sides.into_iter().flatten().map(move |color| (at, color))
    })
}

/// Adds a box's outline, its corners rounded, as a closed subpath; nothing
/// for an empty box.
pub(crate) fn push_rounded_rect(builder: &mut PathBuilder, rect: Rect, corners: Corners) {
    if rect.is_empty() {
        return;
    }
    let [top_left, top_right, bottom_right, bottom_left] = corners.fitted(rect).0;
    let (left, top, right, bottom) = (rect.x, rect.y, rect.right(), rect.bottom());
    builder.move_to(left + top_left, top);
    builder.line_to(right - top_right, top);
    corner(builder, (right - top_right, top), (right, top + top_right), top_right, Turn::Down);
    builder.line_to(right, bottom - bottom_right);
    corner(
        builder,
        (right, bottom - bottom_right),
        (right - bottom_right, bottom),
        bottom_right,
        Turn::Left,
    );
    builder.line_to(left + bottom_left, bottom);
    corner(
        builder,
        (left + bottom_left, bottom),
        (left, bottom - bottom_left),
        bottom_left,
        Turn::Up,
    );
    builder.line_to(left, top + top_left);
    corner(builder, (left, top + top_left), (left + top_left, top), top_left, Turn::Right);
    builder.close();
}

/// Which way the outline turns at a corner, going clockwise.
#[derive(Clone, Copy)]
enum Turn {
    Down,
    Left,
    Up,
    Right,
}

/// A quarter circle of `radius` from `from` to `to`, as a cubic Bézier;
/// nothing for a square corner.
fn corner(builder: &mut PathBuilder, from: (f32, f32), to: (f32, f32), radius: f32, turn: Turn) {
    if radius <= 0.0 {
        return;
    }
    let k = radius * KAPPA;
    // The control points pull along the edge left and the edge reached.
    let (first, second) = match turn {
        Turn::Down => ((from.0 + k, from.1), (to.0, to.1 - k)),
        Turn::Left => ((from.0, from.1 + k), (to.0 + k, to.1)),
        Turn::Up => ((from.0 - k, from.1), (to.0, to.1 + k)),
        Turn::Right => ((from.0, from.1 - k), (to.0 - k, to.1)),
    };
    builder.cubic_to(first.0, first.1, second.0, second.1, to.0, to.1);
}

fn polygon(points: &[(f32, f32)]) -> Option<Path> {
    let (&(x, y), rest) = points.split_first()?;
    let mut builder = PathBuilder::new();
    builder.move_to(x, y);
    for &(x, y) in rest {
        builder.line_to(x, y);
    }
    builder.close();
    builder.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canvas() -> Canvas {
        let mut canvas = Canvas::new(20, 20);
        canvas.clear(Color::BLACK);
        canvas
    }

    #[test]
    fn a_filled_box_covers_its_inside_and_nothing_else() {
        let mut canvas = canvas();
        canvas.fill(Rect::new(5.0, 5.0, 10.0, 10.0), 0.0, Color::WHITE);
        assert_eq!(canvas.pixel(10, 10), Some(Color::WHITE));
        assert_eq!(canvas.pixel(2, 2), Some(Color::BLACK));
    }

    #[test]
    fn only_the_rounded_corners_are_left_out() {
        let mut canvas = canvas();
        let corners = Corners([10.0, 0.0, 0.0, 0.0]);
        canvas.fill(Rect::new(0.0, 0.0, 20.0, 20.0), corners, Color::WHITE);
        assert_eq!(canvas.pixel(0, 0), Some(Color::BLACK));
        assert_eq!(canvas.pixel(19, 0), Some(Color::WHITE));
        assert_eq!(canvas.pixel(10, 10), Some(Color::WHITE));
    }

    #[test]
    fn a_part_drawn_again_is_as_it_was_drawn_whole() {
        let draw = |canvas: &mut Canvas| {
            canvas.fill(canvas.bounds(), 0.0, Color::WHITE);
            let button = Rect::new(3.3, 4.6, 52.0, 30.5);
            canvas.fill(button, 14.0, Color::rgb(0x67_50_A4));
            canvas.stroke_inside(button, 14.0, 2.0, Color::BLACK);
            canvas.fill_circle((70.0, 20.0), 9.4, Color::rgb(0x2D_B5_5D).with_alpha(150));
            let gradient = Gradient::vertical(Color::BLACK, Color::WHITE);
            canvas.fill_gradient(Rect::new(60.0, 30.0, 18.0, 9.0), 4.0, &gradient);
        };
        let mut whole = Canvas::new(80, 40);
        draw(&mut whole);
        let rows = (0..40).flat_map(|top| [(top, 1), (top, 7)]);
        let rows = rows.map(|(top, rows)| Rect::new(0.0, top as f32, 80.0, rows as f32));
        let boxes = (0..80).map(|left| Rect::new(left as f32, left as f32 / 3.0, 9.0, 12.0));
        for part in rows.chain(boxes) {
            let mut again = Canvas::new(80, 40);
            again.copy_from(&whole);
            again.push_clip(part);
            draw(&mut again);
            again.pop_clip();
            assert!(again.rgba() == whole.rgba(), "{part:?} again");
        }
    }

    #[test]
    fn a_ring_leaves_its_middle_alone() {
        let mut canvas = canvas();
        canvas.stroke_inside(Rect::new(0.0, 0.0, 20.0, 20.0), 0.0, 2.0, Color::WHITE);
        assert_eq!(canvas.pixel(0, 10), Some(Color::WHITE));
        assert_eq!(canvas.pixel(10, 10), Some(Color::BLACK));
    }

    #[test]
    fn a_gradient_goes_from_its_first_color_to_its_last() {
        let mut canvas = Canvas::new(4, 100);
        let gradient = Gradient::vertical(Color::BLACK, Color::WHITE);
        canvas.fill_gradient(Rect::new(0.0, 0.0, 4.0, 100.0), 0.0, &gradient);
        assert!(canvas.pixel(1, 0).unwrap().red < 10);
        assert!(canvas.pixel(1, 99).unwrap().red > 245);
    }

    #[test]
    fn a_fade_from_nothing_never_passes_through_grey() {
        let mut canvas = Canvas::new(4, 100);
        canvas.fill(Rect::new(0.0, 0.0, 4.0, 100.0), 0.0, Color::WHITE);
        let clear = Color::argb(0);
        let stops = vec![(0.0, Color::WHITE), (0.5, clear), (1.0, Color::WHITE)];
        let gradient = Gradient { angle: 180.0, stops };
        canvas.fill_gradient(Rect::new(0.0, 0.0, 4.0, 100.0), 0.0, &gradient);
        assert!((0..100).all(|row| canvas.pixel(1, row).unwrap().red > 250));
    }

    #[test]
    fn a_gradient_at_90_degrees_runs_left_to_right() {
        let mut canvas = Canvas::new(100, 4);
        let gradient =
            Gradient { angle: 90.0, stops: vec![(0.0, Color::BLACK), (1.0, Color::WHITE)] };
        canvas.fill_gradient(Rect::new(0.0, 0.0, 100.0, 4.0), 0.0, &gradient);
        assert!(canvas.pixel(0, 1).unwrap().red < 10);
        assert!(canvas.pixel(99, 1).unwrap().red > 245);
    }

    #[test]
    fn a_triangle_fills_its_inside() {
        let mut canvas = canvas();
        canvas.fill_polygon(&[(0.0, 0.0), (20.0, 0.0), (0.0, 20.0)], Color::WHITE);
        assert_eq!(canvas.pixel(3, 3), Some(Color::WHITE));
        assert_eq!(canvas.pixel(17, 17), Some(Color::BLACK));
    }
}
