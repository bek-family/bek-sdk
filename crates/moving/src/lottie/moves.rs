//! What changes with time: a number or a few, and a line's shape; each
//! known at some moments, and between them by how fast it goes from one to
//! the next.

use serde_json::Value;
use tiny_skia::Path;
use tiny_skia::PathBuilder;

/// How it goes between two moments: a curve's two middle points, of each
/// of its numbers or of all of them.
type Ease = (Vec<f32>, Vec<f32>);

struct Key<T> {
    at: f32,
    value: T,
    /// None when it stays until the next one.
    ease: Option<(Ease, Ease)>,
    /// Where it goes by between them, when that is not straight.
    bend: Option<(Vec<f32>, Vec<f32>)>,
}

/// What is `T` at each moment.
pub struct Moves<T>(Vec<Key<T>>);

/// What a value can be: read, and between two others.
pub trait Part: Clone {
    fn read(value: &Value) -> Option<Self>;
    /// It between `self` and `next`, `part` of each number of the way.
    fn between(&self, next: &Self, part: &dyn Fn(usize) -> f32) -> Self;
}

pub fn number(value: &Value) -> f32 {
    value.as_f64().unwrap_or_default() as f32
}

pub fn numbers(value: &Value) -> Vec<f32> {
    value.as_array().map_or_else(|| vec![number(value)], |all| all.iter().map(number).collect())
}

fn mixed(one: f32, other: f32, part: f32) -> f32 {
    one + (other - one) * part
}

impl Part for Vec<f32> {
    fn read(value: &Value) -> Option<Self> {
        (!value.is_null()).then(|| numbers(value))
    }

    fn between(&self, next: &Self, part: &dyn Fn(usize) -> f32) -> Self {
        let pairs = self.iter().zip(next).enumerate();
        pairs.map(|(at, (one, other))| mixed(*one, *other, part(at))).collect()
    }
}

/// A line of curves: its corners, each with the points that bend the line
/// before it and after it, as they are from the corner.
#[derive(Clone, Debug, Default)]
pub struct Line {
    corners: Vec<[f32; 6]>,
    closed: bool,
}

impl Part for Line {
    fn read(value: &Value) -> Option<Self> {
        let value = value.as_array().map_or(Some(value), |one| one.first())?;
        let points = |name: &str| value.get(name)?.as_array();
        let (at, before, behind) = (points("v")?, points("i")?, points("o")?);
        let corner = |((at, before), behind): ((&Value, &Value), &Value)| {
            let (at, before, behind) = (numbers(at), numbers(before), numbers(behind));
            let of = |point: &[f32], side: usize| point.get(side).copied().unwrap_or_default();
            [of(&at, 0), of(&at, 1), of(&before, 0), of(&before, 1), of(&behind, 0), of(&behind, 1)]
        };
        let corners = at.iter().zip(before).zip(behind).map(corner).collect();
        let closed = value.get("c").and_then(Value::as_bool).unwrap_or_default();
        Some(Self { corners, closed })
    }

    fn between(&self, next: &Self, part: &dyn Fn(usize) -> f32) -> Self {
        let part = part(0);
        let mix = |(one, other): (&[f32; 6], &[f32; 6])| {
            std::array::from_fn(|at| mixed(one[at], other[at], part))
        };
        let corners = self.corners.iter().zip(&next.corners).map(mix).collect();
        Self { corners, closed: self.closed }
    }
}

impl Line {
    pub fn path(&self) -> Option<Path> {
        let mut path = PathBuilder::new();
        let first = self.corners.first()?;
        path.move_to(first[0], first[1]);
        let mut to = |from: &[f32; 6], next: &[f32; 6]| {
            let (one, two) =
                ((from[0] + from[4], from[1] + from[5]), (next[0] + next[2], next[1] + next[3]));
            path.cubic_to(one.0, one.1, two.0, two.1, next[0], next[1]);
        };
        for pair in self.corners.windows(2) {
            to(&pair[0], &pair[1]);
        }
        if self.closed {
            to(self.corners.last()?, first);
            path.close();
        }
        path.finish()
    }
}

impl<T: Part> Moves<T> {
    /// What `value`, a property of the drawing, says.
    pub fn read(value: &Value) -> Option<Self> {
        let known = value.get("k")?;
        let moves =
            known.as_array().filter(|keys| keys.first().is_some_and(|key| key.get("t").is_some()));
        let Some(keys) = moves else {
            return Some(Self(vec![Key {
                at: 0.0,
                value: T::read(known)?,
                ease: None,
                bend: None,
            }]));
        };
        let mut all: Vec<Key<T>> = Vec::with_capacity(keys.len());
        // The last may say its moment alone: its value is the end of the one
        // before it.
        let mut end = None;
        for key in keys {
            let value = key.get("s").and_then(T::read).or_else(|| end.take())?;
            end = key.get("e").and_then(T::read);
            let point = |name: &str| {
                let it = key.get(name)?;
                Some((numbers(it.get("x")?), numbers(it.get("y")?)))
            };
            let holds = key.get("h").is_some_and(|holds| number(holds) > 0.0);
            let bend = |name: &str| key.get(name).map(numbers);
            let curved = |by: &Vec<f32>| by.iter().any(|it| it.abs() > 0.001);
            all.push(Key {
                at: number(&key["t"]),
                value,
                ease: if holds { None } else { point("o").zip(point("i")) },
                bend: bend("to").zip(bend("ti")).filter(|(to, ti)| curved(to) || curved(ti)),
            });
        }
        (!all.is_empty()).then_some(Self(all))
    }

    /// Which key `at` is after, and what part of the way to the next each of
    /// its numbers has gone; none when it stays there.
    fn place(&self, at: f32) -> (usize, Option<impl Fn(usize) -> f32>) {
        let after = self.0.iter().rposition(|key| key.at <= at);
        let from = after.unwrap_or(0);
        let next = after.and_then(|_| self.0.get(from + 1));
        let way = next.and_then(|next| {
            let key = &self.0[from];
            let (out, into) = key.ease.as_ref()?;
            let gone = (at - key.at) / (next.at - key.at).max(0.001);
            Some(move |number: usize| eased(gone, (of(out, number), of(into, number))))
        });
        (from, way)
    }

    pub fn value(&self, at: f32) -> T {
        let (from, way) = self.place(at);
        let key = &self.0[from];
        way.map_or_else(
            || key.value.clone(),
            |way| key.value.between(&self.0[from + 1].value, &way),
        )
    }
}

impl Moves<Vec<f32>> {
    pub fn one(&self, at: f32) -> f32 {
        self.value(at).first().copied().unwrap_or_default()
    }

    /// A place, gone to along the line between its moments.
    pub fn spot(&self, at: f32) -> (f32, f32) {
        let (from, way) = self.place(at);
        let key = &self.0[from];
        let spot = match (way, &key.bend) {
            (Some(way), Some(bend)) => along(&key.value, &self.0[from + 1].value, bend, way(0)),
            _ => self.value(at),
        };
        (spot.first().copied().unwrap_or_default(), spot.get(1).copied().unwrap_or_default())
    }
}

fn of((xs, ys): &Ease, number: usize) -> (f32, f32) {
    let one = |all: &[f32]| all.get(number).or(all.last()).copied().unwrap_or_default();
    (one(xs), one(ys))
}

/// A point of a curve from 0 to 1 by two others.
fn curve(one: f32, two: f32, at: f32) -> f32 {
    let left = 1.0 - at;
    3.0 * left * left * at * one + 3.0 * left * at * at * two + at * at * at
}

/// How far it is come when `gone` of the time is.
fn eased(gone: f32, (one, two): ((f32, f32), (f32, f32))) -> f32 {
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..14 {
        let middle = f32::midpoint(low, high);
        if curve(one.0, two.0, middle) < gone { low = middle } else { high = middle }
    }
    curve(one.1, two.1, f32::midpoint(low, high))
}

/// The point `part` of the way from `one` to `two`, by the line they bend.
fn along(one: &[f32], two: &[f32], (to, ti): &(Vec<f32>, Vec<f32>), part: f32) -> Vec<f32> {
    const STEPS: u8 = 24;
    let point = |at: f32| -> [f32; 2] {
        let left = 1.0 - at;
        std::array::from_fn(|side| {
            let of = |all: &[f32]| all.get(side).copied().unwrap_or_default();
            let (from, end) = (of(one), of(two));
            left * left * left * from
                + 3.0 * left * left * at * (from + of(to))
                + 3.0 * left * at * at * (end + of(ti))
                + at * at * at * end
        })
    };
    let points: Vec<[f32; 2]> =
        (0..=STEPS).map(|at| point(f32::from(at) / f32::from(STEPS))).collect();
    let long = |pair: &[[f32; 2]]| (pair[1][0] - pair[0][0]).hypot(pair[1][1] - pair[0][1]);
    let mut left = points.windows(2).map(long).sum::<f32>() * part;
    for pair in points.windows(2) {
        let its = long(pair);
        if left <= its && its > 0.0 {
            return vec![
                mixed(pair[0][0], pair[1][0], left / its),
                mixed(pair[0][1], pair[1][1], left / its),
            ];
        }
        left -= its;
    }
    if part <= 0.0 { one.to_vec() } else { two.to_vec() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(json: &str) -> Moves<Vec<f32>> {
        Moves::read(&serde_json::from_str(json).unwrap()).unwrap()
    }

    #[test]
    fn a_number_goes_from_one_moment_to_the_next() {
        let moves = read(
            r#"{"k":[{"t":10,"s":[0],"o":{"x":[0.3],"y":[0.3]},"i":{"x":[0.7],"y":[0.7]}},
                {"t":20,"s":[100],"h":1},{"t":30,"s":[7]}]}"#,
        );
        let at = |at: f32| moves.one(at);
        let seen = [0.0, 10.0, 20.0, 29.0, 40.0].map(at);
        assert_eq!(seen, [0.0, seen[1], 100.0, 100.0, 7.0]);
        assert!((at(15.0) - 50.0).abs() < 0.5 && at(12.0) < at(13.0));
        assert!((read(r#"{"k":5}"#).one(3.0) - 5.0).abs() < 0.001);
    }

    #[test]
    fn a_place_goes_by_its_bent_line() {
        let moves = read(
            r#"{"k":[{"t":0,"s":[0,0],"to":[0,50],"ti":[0,50],"o":{"x":0.3,"y":0.3},
                "i":{"x":0.7,"y":0.7}},{"t":10,"s":[100,0]}]}"#,
        );
        let (x, y) = moves.spot(5.0);
        assert!((x - 50.0).abs() < 1.0 && (y - 37.5).abs() < 1.0, "{x} {y}");
    }
}
