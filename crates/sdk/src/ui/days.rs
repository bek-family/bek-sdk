//! Days to pick from: a month's, week by week, and a week's in a strip, under
//! their weekdays' names in the phone's language.

use super::node::Node;
use super::parts::{Soft, act};
use crate::date::{self, Date, Month, monday_of, weekday};

/// The first weekday of the weekend, counted from Monday: Saturday.
const WEEKEND: usize = 5;
/// The most dots under a day.
const MOST_DOTS: usize = 3;

/// The day picked and today, as days since 1970-01-01.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Marked {
    pub picked: i64,
    pub today: i64,
}

/// A month: its weekdays' names, then its weeks whole, the days beside its
/// own faint; `dots` are the colours of what is on a day, and a tap on a day
/// sends what `pick` makes of it.
#[must_use]
pub fn month<M: Clone + 'static>(
    month: Month,
    marked: Marked,
    dots: impl Fn(i64) -> Vec<Soft>,
    pick: impl Fn(i64) -> M,
) -> Node<M> {
    let first = month.first_day();
    let (from, last) = (monday_of(first), first + month.days() - 1);
    let day = |day: i64| {
        let dots = dots(day).into_iter().take(MOST_DOTS);
        let dots = dots.map(|colour| Node::new("i").class(colour.class()));
        one(day, marked)
            .class_if("beside", !(first..=last).contains(&day))
            .child(Node::new("b").text(Date::of(day).day.to_string()))
            .child(Node::new("x-dots").children(dots))
            .on_tap(pick(day))
    };
    let names = (0..7).map(|day| Node::new("span").text(date::weekday_short(day)));
    Node::new("x-month")
        .child(Node::new("x-weekdays").children(names))
        .child(Node::new("x-days").children((from..monday_of(last) + 7).map(day)))
}

/// The week from `monday` on in a strip, each day under its weekday's name.
#[must_use]
pub fn week_strip<M: Clone + 'static>(
    monday: i64,
    marked: Marked,
    pick: impl Fn(i64) -> M,
) -> Node<M> {
    let day = |day: i64| {
        one(day, marked)
            .child(Node::new("span").text(date::weekday_short(weekday(day))))
            .child(Node::new("b").text(Date::of(day).day.to_string()))
            .on_tap(pick(day))
    };
    Node::new("x-week").children((monday..monday + 7).map(day))
}

/// What the days under it are of, and the buttons that turn them back and on,
/// named `earlier` and `later`.
#[must_use]
pub fn turning<M: Clone + 'static>(
    words: impl Into<String>,
    (earlier, later): (impl Into<String>, impl Into<String>),
    turn: impl Fn(i32) -> M,
) -> Node<M> {
    Node::new("x-turning")
        .child(Node::new("b").text(words))
        .child(act("chevron_left", earlier, turn(-1)).class("plain"))
        .child(act("chevron_right", later, turn(1)).class("plain"))
}

/// A day, as it is marked, named whole for a screen reader.
fn one<M: Clone + 'static>(day: i64, marked: Marked) -> Node<M> {
    Node::new("x-day")
        .class_if("weekend", weekday(day) >= WEEKEND)
        .class_if("today", day == marked.today)
        .class_if("picked", day == marked.picked)
        .attr("role", "button")
        .attr("aria-label", date::long(day))
}
