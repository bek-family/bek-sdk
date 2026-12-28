//! Drawings in a view (`svg`): lines, circles and arcs, for what boxes
//! cannot show — how much of a day has gone as a ring, a clock's hands, a
//! chart's line. A shape's colour is its CSS `color`, by its class, so that
//! a sheet colours it in both looks.

use super::Node;

/// A point of a drawing, in its own units: across and down.
pub type Point = (f32, f32);

/// A drawing `width` units across and `height` down, as large as its style
/// says, its shapes fitted into it. A shape's line is round at its ends.
#[must_use]
pub fn drawing<M>(
    (width, height): (f32, f32),
    shapes: impl IntoIterator<Item = Node<M>>,
) -> Node<M> {
    Node::new("svg")
        .attr("viewBox", ["0 0", &said(width), &said(height)].join(" "))
        .attr("fill", "none")
        .attr("stroke-linecap", "round")
        .children(shapes)
}

/// A line drawn along `d`, SVG's words for a path, `width` units wide.
#[must_use]
pub fn stroke<M>(d: impl Into<String>, width: f32) -> Node<M> {
    Node::new("path").attr("d", d).attr("stroke", "currentColor").attr("stroke-width", said(width))
}

/// The figure `d` goes round, filled.
#[must_use]
pub fn fill<M>(d: impl Into<String>) -> Node<M> {
    Node::new("path").attr("d", d).attr("fill", "currentColor")
}

/// A disc round `center`.
#[must_use]
pub fn disc<M>(center: Point, radius: f32) -> Node<M> {
    round(center, radius).attr("fill", "currentColor")
}

/// A circle's line round `center`, `width` units wide.
#[must_use]
pub fn circle<M>(center: Point, radius: f32, width: f32) -> Node<M> {
    round(center, radius).attr("stroke", "currentColor").attr("stroke-width", said(width))
}

fn round<M>((x, y): Point, radius: f32) -> Node<M> {
    Node::new("circle").attr("cx", said(x)).attr("cy", said(y)).attr("r", said(radius))
}

/// The path of a straight line from `from` to `to`.
#[must_use]
pub fn line(from: Point, to: Point) -> String {
    [&["M", &pair(from)].concat(), &["L", &pair(to)].concat()].map(String::as_str).concat()
}

/// The path through `points`.
#[must_use]
pub fn through(points: impl IntoIterator<Item = Point>) -> String {
    let steps = points.into_iter().enumerate();
    steps.map(|(at, point)| [if at == 0 { "M" } else { "L" }, &pair(point)].concat()).collect()
}

/// The path of the part of a circle from `from` to `to` turns round it, 0
/// at its top and 0.25 at its right.
#[must_use]
pub fn arc(center: Point, radius: f32, (from, to): (f32, f32)) -> String {
    let to = to.min(from + 0.9999);
    let (first, last) = (on_circle(center, radius, from), on_circle(center, radius, to));
    let far = if to - from > 0.5 { "1" } else { "0" };
    let radius = said(radius);
    [
        ["M", &pair(first)].concat(),
        ["A", &radius, " ", &radius, " 0 ", far, " 1 ", &pair(last)].concat(),
    ]
    .concat()
}

/// The point `turns` round the circle from its top.
#[must_use]
pub fn on_circle((x, y): Point, radius: f32, turns: f32) -> Point {
    let (sin, cos) = (turns * std::f32::consts::TAU).sin_cos();
    (x + radius * sin, y - radius * cos)
}

/// A number as a drawing has it: to a hundredth of a unit.
fn said(number: f32) -> String {
    ((number * 100.0).round() / 100.0).to_string()
}

fn pair((x, y): Point) -> String {
    [said(x), said(y)].join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_arc_goes_from_the_top_the_way_the_hands_do() {
        assert_eq!(arc((50.0, 50.0), 40.0, (0.0, 0.25)), "M50 10A40 40 0 0 1 90 50");
        let most = arc((50.0, 50.0), 40.0, (0.0, 0.75));
        assert_eq!(most, "M50 10A40 40 0 1 1 10 50");
        let whole = arc((50.0, 50.0), 40.0, (0.0, 1.0));
        assert!(whole.starts_with("M50 10A40 40 0 1 1 49.97"), "{whole}: not nothing");
    }

    #[test]
    fn lines_go_through_their_points() {
        assert_eq!(line((0.0, 1.5), (2.0, 3.0)), "M0 1.5L2 3");
        assert_eq!(through([(0.0, 0.0), (1.0, 2.0), (3.004, 4.0)]), "M0 0L1 2L3 4");
        assert_eq!(through([]), "");
    }
}
