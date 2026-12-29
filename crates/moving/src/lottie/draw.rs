//! A moment of a drawing, painted.

use std::collections::BTreeMap;

use tiny_skia::{
    BlendMode, Color, FillRule, GradientStop, IntRect, LinearGradient, Mask, MaskType, Paint, Path,
    PathBuilder, PathSegment, Pixmap, PixmapPaint, Point, RadialGradient, Rect, Shader, SpreadMode,
    StrokeDash, Transform,
};

use super::after;
use super::moves::Moves;
use super::read::{self, Ink, Item, Layer, Place, Spot, What};

/// How deep a drawing may be in others.
const DEEP: u8 = 8;

/// How what is painted is seen: where on the page it is, and how much of
/// it is let through.
#[derive(Clone, Copy)]
pub struct Seen {
    place: Transform,
    part: f32,
    deep: u8,
}

impl Seen {
    pub fn new(scale: f32) -> Self {
        Self { place: Transform::from_scale(scale, scale), part: 1.0, deep: 0 }
    }

    /// The same, on a page that begins at the corner of `there`.
    fn from(self, there: IntRect) -> Self {
        let place = self.place.post_translate(-(there.x() as f32), -(there.y() as f32));
        Self { place, ..self }
    }
}

pub struct Painter<'a> {
    pub parts: &'a BTreeMap<String, Vec<Layer>>,
    pub rate: f32,
}

/// Lines painted at once: with what, and where the group they are of is.
struct Painted<'a> {
    lines: Vec<Path>,
    with: With<'a>,
    place: Transform,
    part: f32,
}

impl Painted<'_> {
    /// How far it reaches on the page, at the most.
    fn reach(&self, at: f32) -> Option<Rect> {
        let there = around(self.lines.iter().filter_map(|line| reach_of(line, self.place)))?;
        let With::Stroke(_, stroke) = self.with else {
            return Some(there);
        };
        // Its corners may be sharp.
        let (sx, sy) = self.place.get_scale();
        let past = stroke.width.one(at) * sx.max(sy) * stroke.limit.max(1.5);
        there.outset(past, past)
    }
}

/// How far a line at a place reaches there, and what is smoothed beside it.
fn reach_of(line: &Path, place: Transform) -> Option<Rect> {
    line.bounds().transform(place)?.outset(1.0, 1.0)
}

fn around(all: impl Iterator<Item = Rect>) -> Option<Rect> {
    all.reduce(|one, other| one.join(&other).unwrap_or(one))
}

#[derive(Clone, Copy)]
enum With<'a> {
    Fill(&'a read::Paint, FillRule),
    Stroke(&'a read::Paint, &'a read::Stroke),
}

fn one(moves: Option<&Moves<Vec<f32>>>, at: f32, or: f32) -> f32 {
    moves.map_or(or, |moves| moves.one(at))
}

impl Place {
    fn at(&self, at: f32) -> Transform {
        let spot = |moves: Option<&Moves<Vec<f32>>>| moves.map_or((0.0, 0.0), |it| it.spot(at));
        let (x, y) = match &self.spot {
            Spot::Whole(whole) => spot(whole.as_ref()),
            Spot::Sides(x, y) => (one(x.as_ref(), at, 0.0), one(y.as_ref(), at, 0.0)),
        };
        let anchor = spot(self.anchor.as_ref());
        let (wide, high) = self.scale.as_ref().map_or((100.0, 100.0), |it| it.spot(at));
        let mut place = Transform::from_translate(x, y);
        place = place.pre_concat(Transform::from_rotate(one(self.turn.as_ref(), at, 0.0)));
        let skew = one(self.skew.as_ref(), at, 0.0);
        if skew.abs() > 0.001 {
            let axis = one(self.skew_axis.as_ref(), at, 0.0);
            place = place
                .pre_concat(Transform::from_rotate(axis))
                .pre_concat(Transform::from_skew((-skew).to_radians().tan(), 0.0))
                .pre_concat(Transform::from_rotate(-axis));
        }
        place.pre_scale(wide / 100.0, high / 100.0).pre_translate(-anchor.0, -anchor.1)
    }

    fn seen(&self, at: f32) -> f32 {
        (one(self.seen.as_ref(), at, 100.0) / 100.0).clamp(0.0, 1.0)
    }
}

impl Painter<'_> {
    /// `layers`, the first over the others, at the frame `at`.
    pub fn layers(&self, layers: &[Layer], at: f32, seen: Seen, page: &mut Pixmap) {
        for (order, layer) in layers.iter().enumerate().rev() {
            if layer.is_matte || !is_there(layer, at) {
                continue;
            }
            let matte = layer.matte.and_then(|(which, out)| {
                let by_index = |index| layers.iter().find(|it| it.index == Some(index));
                let before = || layers.get(order.checked_sub(1)?);
                which.map_or_else(before, by_index).map(|matte| (matte, out))
            });
            if layer.matte.is_none() && layer.masks.is_empty() {
                self.layer(layers, layer, at, seen, page);
                continue;
            }
            self.masked((layers, layer), matte, at, seen, page);
        }
    }

    /// A layer painted as far as its masks and its matte leave it: only what
    /// may be left of it, on a page of its own from its corner on.
    fn masked(
        &self,
        (layers, layer): (&[Layer], &Layer),
        matte: Option<(&Layer, bool)>,
        at: f32,
        seen: Seen,
        page: &mut Pixmap,
    ) {
        let left = self.left_of((layers, layer), matte, at, seen, page);
        let apart = left.and_then(|left| Some((left, Pixmap::new(left.width(), left.height())?)));
        let Some((left, mut apart)) = apart else {
            return;
        };
        let within = seen.from(left);
        self.layer(layers, layer, at, within, &mut apart);
        mask_by_lines(layers, layer, at, within, &mut apart);
        if let Some((matte, out)) = matte {
            let mut mask = Pixmap::new(left.width(), left.height());
            if let Some(mask) = mask.as_mut().filter(|_| is_there(matte, at)) {
                self.layer(layers, matte, at, within, mask);
            }
            if let Some(mask) = mask {
                let mut mask = Mask::from_pixmap(mask.as_ref(), MaskType::Alpha);
                if out {
                    mask.invert();
                }
                apart.apply_mask(&mask);
            }
        }
        let paint = PixmapPaint { blend_mode: BlendMode::SourceOver, ..PixmapPaint::default() };
        page.draw_pixmap(left.x(), left.y(), apart.as_ref(), &paint, Transform::identity(), None);
    }

    /// Where on the page something may be left of a layer once its masks and
    /// its matte have had theirs; none when nothing is.
    fn left_of(
        &self,
        (layers, layer): (&[Layer], &Layer),
        matte: Option<(&Layer, bool)>,
        at: f32,
        seen: Seen,
        page: &Pixmap,
    ) -> Option<IntRect> {
        let whole = Rect::from_xywh(0.0, 0.0, page.width() as f32, page.height() as f32)?;
        let mut left = whole.intersect(&self.reach(layers, layer, at, seen)?)?;
        if !layer.masks.is_empty() {
            let place = after(place_of(layers, layer, at), seen.place);
            let lines = layer.masks.iter().filter_map(|mask| mask.line.value(at).path());
            left = left.intersect(&around(lines.filter_map(|line| reach_of(&line, place)))?)?;
        }
        if let Some((matte, false)) = matte {
            left = left.intersect(&self.reach(layers, matte, at, seen)?)?;
        }
        left.round_out()
    }

    /// How far a layer reaches on the page, at the most.
    fn reach(&self, layers: &[Layer], layer: &Layer, at: f32, seen: Seen) -> Option<Rect> {
        let place = after(place_of(layers, layer, at), seen.place);
        match &layer.what {
            What::Shapes(items) => {
                let mut painted = Vec::new();
                gather(items, at, &Group { place, part: 1.0, trims: Vec::new() }, &mut painted);
                around(painted.iter().filter_map(|painted| painted.reach(at)))
            }
            What::Part(name, moment) => {
                let its = self.parts.get(name).filter(|_| seen.deep < DEEP)?;
                let its_at = self.moment(layer, moment.as_ref(), at);
                let within = Seen { place, deep: seen.deep + 1, ..seen };
                let there = its.iter().filter(|it| !it.is_matte && is_there(it, its_at));
                around(there.filter_map(|it| self.reach(its, it, its_at, within)))
            }
            What::Plain(wide, high, _) => Rect::from_xywh(0.0, 0.0, *wide, *high)?.transform(place),
            What::Nothing => None,
        }
    }

    /// The frame that a drawing in this one, which `layer` is, is at.
    fn moment(&self, layer: &Layer, moment: Option<&Moves<Vec<f32>>>, at: f32) -> f32 {
        let runs = || (at - layer.start) / layer.slower;
        moment.map_or_else(runs, |moment| moment.one(at) * self.rate)
    }

    fn layer(&self, layers: &[Layer], layer: &Layer, at: f32, seen: Seen, page: &mut Pixmap) {
        let place = after(place_of(layers, layer, at), seen.place);
        let part = seen.part * layer.place.seen(at);
        if part <= 0.0 {
            return;
        }
        match &layer.what {
            What::Shapes(items) => {
                let mut painted = Vec::new();
                let begins = Group { place, part, trims: Vec::new() };
                gather(items, at, &begins, &mut painted);
                for painted in painted.iter().rev() {
                    paint(painted, at, page);
                }
            }
            What::Part(name, moment) => {
                let Some(its) = self.parts.get(name).filter(|_| seen.deep < DEEP) else {
                    return;
                };
                let its_at = self.moment(layer, moment.as_ref(), at);
                self.layers(its, its_at, Seen { place, part, deep: seen.deep + 1 }, page);
            }
            What::Plain(wide, high, colour) => {
                let mut colour = *colour;
                colour.apply_opacity(part);
                let mut paint = Paint::default();
                paint.set_color(colour);
                if let Some(rect) = Rect::from_xywh(0.0, 0.0, *wide, *high) {
                    page.fill_rect(rect, &paint, place, None);
                }
            }
            What::Nothing => {}
        }
    }
}

fn is_there(layer: &Layer, at: f32) -> bool {
    layer.from <= at && at < layer.to
}

/// Where a layer is, moved with those it moves with.
fn place_of(layers: &[Layer], layer: &Layer, at: f32) -> Transform {
    let mut place = layer.place.at(at);
    let mut parent = layer.parent;
    for _ in 0..layers.len() {
        let Some(it) = parent.and_then(|index| layers.iter().find(|it| it.index == Some(index)))
        else {
            break;
        };
        place = after(place, it.place.at(at));
        parent = it.parent;
    }
    place
}

/// What of `page` the layer's own masks leave.
fn mask_by_lines(layers: &[Layer], layer: &Layer, at: f32, seen: Seen, page: &mut Pixmap) {
    if layer.masks.is_empty() {
        return;
    }
    let place = after(place_of(layers, layer, at), seen.place);
    let Some(mut left) = Pixmap::new(page.width(), page.height()) else {
        return;
    };
    for mask in &layer.masks {
        let mut paint = Paint { anti_alias: true, ..Paint::default() };
        let part = one(mask.seen.as_ref(), at, 100.0) / 100.0;
        paint.set_color(
            Color::from_rgba(0.0, 0.0, 0.0, part.clamp(0.0, 1.0)).unwrap_or(Color::BLACK),
        );
        if let Some(line) = mask.line.value(at).path() {
            left.fill_path(&line, &paint, FillRule::Winding, place, None);
        }
    }
    page.apply_mask(&Mask::from_pixmap(left.as_ref(), MaskType::Alpha));
}

/// What the lines of a group are drawn by: where it is, how much of it is
/// let through, and what parts of its lines there are.
struct Group {
    place: Transform,
    part: f32,
    trims: Vec<(f32, f32)>,
}

/// The lines of `items` painted, the uppermost first; and the lines
/// themselves, for what paints them under these.
fn gather<'a>(
    items: &'a [Item],
    at: f32,
    group: &Group,
    painted: &mut Vec<Painted<'a>>,
) -> Vec<Path> {
    let mut lines: Vec<Path> = Vec::new();
    for (order, item) in items.iter().enumerate() {
        let mut add = |line: Option<Path>| {
            let trimmed = |line| {
                trims_after(&items[order..], at, &group.trims).into_iter().try_fold(line, trim)
            };
            lines.extend(line.and_then(trimmed));
        };
        match item {
            Item::Line(line) => add(line.value(at).path()),
            Item::Oval { at: spot, size } => add(oval(spot.spot(at), size.spot(at))),
            Item::Box { at: spot, size, round } => {
                add(boxed(spot.spot(at), size.spot(at), one(round.as_ref(), at, 0.0)));
            }
            Item::Group(its, place) => {
                let moved = place.at(at);
                let inner = Group {
                    place: after(moved, group.place),
                    part: group.part * place.seen(at),
                    trims: trims_after(&items[order..], at, &group.trims),
                };
                let its = gather(its, at, &inner, painted);
                lines.extend(its.into_iter().filter_map(|line| line.transform(moved)));
            }
            Item::Fill(paint, rule) => painted.push(Painted {
                lines: lines.clone(),
                with: With::Fill(paint, *rule),
                place: group.place,
                part: group.part,
            }),
            Item::Stroke(paint, stroke) => painted.push(Painted {
                lines: lines.clone(),
                with: With::Stroke(paint, stroke),
                place: group.place,
                part: group.part,
            }),
            Item::Trim { .. } => {}
        }
    }
    lines
}

/// The parts taken of a line by what is after it in its group, and by what
/// its group is under.
fn trims_after(items: &[Item], at: f32, outer: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let own = items.iter().filter_map(|item| match item {
        Item::Trim { from, to, moved } => {
            let moved = one(moved.as_ref(), at, 0.0) / 360.0;
            let (from, to) = (from.one(at) / 100.0, to.one(at) / 100.0);
            Some((from.min(to) + moved, from.max(to) + moved))
        }
        _ => None,
    });
    own.chain(outer.iter().copied()).collect()
}

fn oval((x, y): (f32, f32), (wide, high): (f32, f32)) -> Option<Path> {
    PathBuilder::from_oval(Rect::from_xywh(x - wide / 2.0, y - high / 2.0, wide, high)?)
}

fn boxed((x, y): (f32, f32), (wide, high): (f32, f32), round: f32) -> Option<Path> {
    /// How far a curve's points are for it to be a quarter of a circle.
    const CURVE: f32 = 0.5523;
    let (left, top, right, bottom) =
        (x - wide / 2.0, y - high / 2.0, x + wide / 2.0, y + high / 2.0);
    let round = round.min(wide / 2.0).min(high / 2.0).max(0.0);
    let near = round * (1.0 - CURVE);
    let mut path = PathBuilder::new();
    path.move_to(right, top + round);
    path.line_to(right, bottom - round);
    path.cubic_to(right, bottom - near, right - near, bottom, right - round, bottom);
    path.line_to(left + round, bottom);
    path.cubic_to(left + near, bottom, left, bottom - near, left, bottom - round);
    path.line_to(left, top + round);
    path.cubic_to(left, top + near, left + near, top, left + round, top);
    path.line_to(right - round, top);
    path.cubic_to(right - near, top, right, top + near, right, top + round);
    path.close();
    path.finish()
}

/// What of `line` is from one part of its length to another; past its end
/// it goes on from its beginning.
fn trim(line: Path, (from, to): (f32, f32)) -> Option<Path> {
    if to - from >= 1.0 {
        return Some(line);
    }
    let (from, to) = (from - from.floor(), to - from.floor());
    let points = flat(&line);
    let long: f32 = points.windows(2).map(|pair| distance(pair[0], pair[1])).sum();
    let mut path = PathBuilder::new();
    let mut take = |from: f32, to: f32| {
        let mut gone = 0.0;
        let mut begun = false;
        for pair in points.windows(2) {
            let its = distance(pair[0], pair[1]);
            let (start, end) = ((from - gone).max(0.0), (to - gone).min(its));
            if end > start {
                let at = |part: f32| {
                    let part = part / its;
                    let mix = |one: f32, other: f32| one + (other - one) * part;
                    (mix(pair[0].x, pair[1].x), mix(pair[0].y, pair[1].y))
                };
                if !begun {
                    let (x, y) = at(start);
                    path.move_to(x, y);
                    begun = true;
                }
                let (x, y) = at(end);
                path.line_to(x, y);
            }
            gone += its;
        }
    };
    take(from * long, to.min(1.0) * long);
    if to > 1.0 {
        take(0.0, (to - 1.0) * long);
    }
    path.finish()
}

fn distance(one: Point, other: Point) -> f32 {
    (one.x - other.x).hypot(one.y - other.y)
}

/// A line of curves as one of short straight ones.
fn flat(line: &Path) -> Vec<Point> {
    const STEPS: u8 = 16;
    let mut points: Vec<Point> = Vec::new();
    let mut first = Point::zero();
    for segment in line.segments() {
        let last = points.last().copied().unwrap_or_default();
        match segment {
            PathSegment::MoveTo(to) => {
                first = to;
                points.push(to);
            }
            PathSegment::LineTo(to) | PathSegment::QuadTo(_, to) => points.push(to),
            PathSegment::CubicTo(one, two, to) => {
                points.extend((1..=STEPS).map(|step| {
                    let at = f32::from(step) / f32::from(STEPS);
                    let left = 1.0 - at;
                    let of = |from: f32, one: f32, two: f32, to: f32| {
                        left * left * left * from
                            + 3.0 * left * left * at * one
                            + 3.0 * left * at * at * two
                            + at * at * at * to
                    };
                    Point::from_xy(of(last.x, one.x, two.x, to.x), of(last.y, one.y, two.y, to.y))
                }));
            }
            PathSegment::Close => points.push(first),
        }
    }
    points
}

fn paint(painted: &Painted, at: f32, page: &mut Pixmap) {
    let mut path = PathBuilder::new();
    for line in &painted.lines {
        path.push_path(line);
    }
    let Some(path) = path.finish() else {
        return;
    };
    let its = match painted.with {
        With::Fill(paint, _) | With::Stroke(paint, _) => paint,
    };
    let part = painted.part * (one(its.seen.as_ref(), at, 100.0) / 100.0).clamp(0.0, 1.0);
    let Some(shader) = ink(&its.ink, at, part).filter(|_| part > 0.0) else {
        return;
    };
    let paint = Paint { shader, anti_alias: true, ..Paint::default() };
    match painted.with {
        With::Fill(_, rule) => page.fill_path(&path, &paint, rule, painted.place, None),
        With::Stroke(_, stroke) => {
            let dash: Vec<f32> = stroke.dash.iter().map(|it| it.one(at)).collect();
            let from = one(stroke.dash_from.as_ref(), at, 0.0);
            let stroke = tiny_skia::Stroke {
                width: stroke.width.one(at),
                miter_limit: stroke.limit,
                line_cap: stroke.cap,
                line_join: stroke.join,
                dash: StrokeDash::new(dash, from),
            };
            if stroke.width > 0.0 {
                page.stroke_path(&path, &paint, &stroke, painted.place, None);
            }
        }
    }
}

fn ink(ink: &Ink, at: f32, part: f32) -> Option<Shader<'static>> {
    let colour = |of: &[f32], part: f32| {
        let channel = |at: usize| of.get(at).copied().unwrap_or_default().clamp(0.0, 1.0);
        Color::from_rgba(channel(0), channel(1), channel(2), part.clamp(0.0, 1.0))
    };
    match ink {
        Ink::Plain(moves) => colour(&moves.value(at), part).map(Shader::SolidColor),
        Ink::Shaded { round, from, to, count, stops } => {
            let stops = stops.value(at);
            let (colours, seen) = stops.split_at_checked(count * 4)?;
            let mut at_places: Vec<f32> = colours.chunks(4).map(|it| it[0]).collect();
            at_places.extend(seen.as_chunks::<2>().0.iter().map(|it| it[0]));
            at_places.sort_by(f32::total_cmp);
            let stop = |place: &f32| {
                let own = along(colours, 4, *place);
                let seen = along(seen, 2, *place).first().copied().unwrap_or(1.0);
                Some(GradientStop::new(*place, colour(&own, part * seen)?))
            };
            let stops: Vec<GradientStop> = at_places.iter().filter_map(stop).collect();
            let point = |(x, y): (f32, f32)| Point::from_xy(x, y);
            let (from, to) = (point(from.spot(at)), point(to.spot(at)));
            let same = Transform::identity();
            if *round {
                let radius = distance(from, to).max(0.001);
                RadialGradient::new(from, 0.0, from, radius, stops, SpreadMode::Pad, same)
            } else {
                LinearGradient::new(from, to, stops, SpreadMode::Pad, same)
            }
        }
    }
}

/// What a shade is at `place`: `stops` are of `long` numbers each, the
/// first of them where it is.
fn along(stops: &[f32], long: usize, place: f32) -> Vec<f32> {
    let mut before: Option<&[f32]> = None;
    for stop in stops.chunks_exact(long) {
        if stop[0] >= place {
            let Some(before) = before else {
                return stop[1..].to_vec();
            };
            let part = (place - before[0]) / (stop[0] - before[0]).max(0.0001);
            let mix = |(one, other): (&f32, &f32)| one + (other - one) * part;
            return before[1..].iter().zip(&stop[1..]).map(mix).collect();
        }
        before = Some(stop);
    }
    before.map(|it| it[1..].to_vec()).unwrap_or_default()
}
