//! A drawing read from its JSON.

use std::collections::BTreeMap;

use serde_json::Value;
use tiny_skia::{Color, FillRule, LineCap, LineJoin};

use super::Drawing;
use super::moves::{Line, Moves, Part, number, numbers};

/// A number, or a few, that change with time.
type Numbers = Moves<Vec<f32>>;

pub struct Layer {
    pub what: What,
    pub index: Option<i64>,
    /// The layer it moves with.
    pub parent: Option<i64>,
    /// The frames it is there in, and the one its own time begins at.
    pub from: f32,
    pub to: f32,
    pub start: f32,
    /// How many times slower its own time goes.
    pub slower: f32,
    pub place: Place,
    pub masks: Vec<Mask>,
    /// The layer that says where this one is seen: which it is when that is
    /// not the one before it, and whether it says where it is not.
    pub matte: Option<(Option<i64>, bool)>,
    /// Whether it is only such a one.
    pub is_matte: bool,
}

pub enum What {
    Shapes(Vec<Item>),
    /// Another drawing, and which second of it is shown when.
    Part(String, Option<Numbers>),
    Plain(f32, f32, Color),
    Nothing,
}

/// Where a thing is, how large, turned and seen.
pub struct Place {
    pub spot: Spot,
    pub anchor: Option<Numbers>,
    pub scale: Option<Numbers>,
    pub turn: Option<Numbers>,
    pub skew: Option<Numbers>,
    pub skew_axis: Option<Numbers>,
    pub seen: Option<Numbers>,
}

pub enum Spot {
    Whole(Option<Numbers>),
    /// Across and down, each by itself.
    Sides(Option<Numbers>, Option<Numbers>),
}

pub struct Mask {
    pub line: Moves<Line>,
    pub seen: Option<Numbers>,
}

/// What a layer is drawn of.
pub enum Item {
    Group(Vec<Item>, Place),
    Line(Moves<Line>),
    Oval {
        at: Numbers,
        size: Numbers,
    },
    Box {
        at: Numbers,
        size: Numbers,
        round: Option<Numbers>,
    },
    Fill(Paint, FillRule),
    Stroke(Paint, Stroke),
    /// Of each line before it, only what is from one part of it to another.
    Trim {
        from: Numbers,
        to: Numbers,
        moved: Option<Numbers>,
    },
}

pub struct Paint {
    pub ink: Ink,
    pub seen: Option<Numbers>,
}

pub enum Ink {
    Plain(Numbers),
    Shaded { round: bool, from: Numbers, to: Numbers, count: usize, stops: Numbers },
}

pub struct Stroke {
    pub width: Numbers,
    pub cap: LineCap,
    pub join: LineJoin,
    pub limit: f32,
    /// The dashes, the gaps between them, and where the first begins.
    pub dash: Vec<Numbers>,
    pub dash_from: Option<Numbers>,
}

fn moves<T: Part>(value: &Value, name: &str) -> Option<Moves<T>> {
    Moves::read(value.get(name)?)
}

fn at(value: &Value, name: &str) -> Option<f32> {
    value.get(name).map(number)
}

fn is(value: &Value, name: &str) -> bool {
    value.get(name).is_some_and(|it| it.as_bool().unwrap_or_else(|| number(it) > 0.0))
}

fn all<T>(value: &Value, name: &str, read: impl Fn(&Value) -> Option<T>) -> Vec<T> {
    let items = value.get(name).and_then(Value::as_array);
    items.into_iter().flatten().filter_map(read).collect()
}

impl Drawing {
    /// The drawing `json` is; none for what is not one.
    #[must_use]
    pub fn read(json: &[u8]) -> Option<Self> {
        let value: Value = serde_json::from_slice(json).ok()?;
        let part = |it: &Value| {
            let name = it.get("id")?.as_str()?.to_owned();
            it.get("layers").map(|_| (name, all(it, "layers", layer)))
        };
        let parts: BTreeMap<_, _> = all(&value, "assets", part).into_iter().collect();
        let (from, to) = (at(&value, "ip")?, at(&value, "op")?);
        let (side, rate) = (at(&value, "w")?, at(&value, "fr")?);
        let right = side > 0.0 && rate > 0.0 && to > from;
        right.then(|| Self { side, rate, from, to, layers: all(&value, "layers", layer), parts })
    }
}

fn layer(value: &Value) -> Option<Layer> {
    if is(value, "hd") {
        return None;
    }
    let what = match value.get("ty")?.as_i64()? {
        0 => What::Part(value.get("refId")?.as_str()?.to_owned(), moves(value, "tm")),
        1 => {
            let hex = value.get("sc")?.as_str()?.trim_start_matches('#');
            let [_, red, green, blue] = u32::from_str_radix(hex, 16).ok()?.to_be_bytes();
            What::Plain(
                at(value, "sw")?,
                at(value, "sh")?,
                Color::from_rgba8(red, green, blue, 255),
            )
        }
        4 => What::Shapes(all(value, "shapes", item)),
        _ => What::Nothing,
    };
    let whole = |name: &str| value.get(name).and_then(Value::as_i64);
    Some(Layer {
        what,
        index: whole("ind"),
        parent: whole("parent"),
        from: at(value, "ip")?,
        to: at(value, "op")?,
        start: at(value, "st").unwrap_or_default(),
        slower: at(value, "sr").filter(|it| *it > 0.0).unwrap_or(1.0),
        place: place(value.get("ks")?),
        masks: all(value, "masksProperties", mask),
        matte: whole("tt").filter(|kind| *kind > 0).map(|kind| (whole("tp"), kind == 2)),
        is_matte: is(value, "td"),
    })
}

fn mask(value: &Value) -> Option<Mask> {
    let adds = value.get("mode")?.as_str()? == "a";
    let line = moves(value, "pt").filter(|_| adds)?;
    Some(Mask { line, seen: moves(value, "o") })
}

fn place(value: &Value) -> Place {
    let spot = match value.get("p") {
        Some(spot) if is(spot, "s") => Spot::Sides(moves(spot, "x"), moves(spot, "y")),
        _ => Spot::Whole(moves(value, "p")),
    };
    Place {
        spot,
        anchor: moves(value, "a"),
        scale: moves(value, "s"),
        turn: moves(value, "r"),
        skew: moves(value, "sk"),
        skew_axis: moves(value, "sa"),
        seen: moves(value, "o"),
    }
}

fn item(value: &Value) -> Option<Item> {
    if is(value, "hd") {
        return None;
    }
    Some(match value.get("ty")?.as_str()? {
        "gr" => {
            let its = value.get("it")?.as_array()?;
            let moved = its.iter().find(|it| it.get("ty").and_then(Value::as_str) == Some("tr"));
            Item::Group(all(value, "it", item), place(moved.unwrap_or(&Value::Null)))
        }
        "sh" => Item::Line(moves(value, "ks")?),
        "el" => Item::Oval { at: moves(value, "p")?, size: moves(value, "s")? },
        "rc" => {
            Item::Box { at: moves(value, "p")?, size: moves(value, "s")?, round: moves(value, "r") }
        }
        "fl" | "gf" => {
            let even = at(value, "r").is_some_and(|rule| rule > 1.5);
            Item::Fill(paint(value)?, if even { FillRule::EvenOdd } else { FillRule::Winding })
        }
        "st" | "gs" => Item::Stroke(paint(value)?, stroke(value)?),
        "tm" => Item::Trim {
            from: moves(value, "s")?,
            to: moves(value, "e")?,
            moved: moves(value, "o"),
        },
        // Lines joined into one are drawn as they are.
        _ => return None,
    })
}

fn paint(value: &Value) -> Option<Paint> {
    let ink = if let Some(shade) = value.get("g") {
        Ink::Shaded {
            round: at(value, "t").is_some_and(|kind| kind > 1.5),
            from: moves(value, "s")?,
            to: moves(value, "e")?,
            count: usize::try_from(shade.get("p")?.as_u64()?).ok()?,
            stops: moves(shade, "k")?,
        }
    } else {
        Ink::Plain(moves(value, "c")?)
    };
    Some(Paint { ink, seen: moves(value, "o") })
}

fn stroke(value: &Value) -> Option<Stroke> {
    let kind = |name: &str| at(value, name).unwrap_or(1.0);
    let cap = match kind("lc") {
        it if it > 2.5 => LineCap::Square,
        it if it > 1.5 => LineCap::Round,
        _ => LineCap::Butt,
    };
    let join = match kind("lj") {
        it if it > 2.5 => LineJoin::Bevel,
        it if it > 1.5 => LineJoin::Round,
        _ => LineJoin::Miter,
    };
    let part = |from: bool| {
        move |it: &Value| {
            let begins = it.get("n").and_then(Value::as_str) == Some("o");
            (begins == from).then(|| moves(it, "v")).flatten()
        }
    };
    let limit = value.get("ml").map(numbers).and_then(|it| it.first().copied());
    Some(Stroke {
        width: moves(value, "w")?,
        cap,
        join,
        limit: limit.unwrap_or(4.0),
        dash: all(value, "d", part(false)),
        dash_from: all(value, "d", part(true)).pop(),
    })
}
