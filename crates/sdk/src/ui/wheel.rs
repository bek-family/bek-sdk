//! Wheels: a value turned by a finger, as an hour is set, the ones beside it
//! above and under it. The app keeps the value, and a [`Grip`] for each
//! wheel, which says how many steps a finger has turned it.

use super::Node;

/// What stands between hours and minutes, the same in every language.
const COLON: &str = ":";

/// How many rows of a wheel a finger goes past along the whole of it.
const ROWS: f32 = 5.0;

/// What a finger does to a wheel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Turn {
    /// A tap on a row beside the chosen one: that many steps on.
    By(i32),
    /// It is where along the wheel, from its top (0) to its foot (1).
    At(f32),
    /// It is lifted.
    End,
}

/// A finger on a wheel: where it was when the wheel last went a step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Grip(Option<f32>);

impl Grip {
    /// The steps `turn` turns the wheel on, or back.
    pub fn steps(&mut self, turn: Turn) -> i32 {
        match turn {
            Turn::By(steps) => steps,
            Turn::End => {
                self.0 = None;
                0
            }
            Turn::At(at) => {
                let from = *self.0.get_or_insert(at);
                // Up, the finger brings what is under the chosen one to it.
                let steps = ((from - at) * ROWS).trunc();
                self.0 = Some(from - steps / ROWS);
                whole(steps)
            }
        }
    }
}

#[allow(clippy::cast_possible_truncation)]
fn whole(steps: f32) -> i32 {
    steps as i32
}

/// `value` turned `steps` on, round past `count` to 0.
#[must_use]
pub fn turned(value: u32, steps: i32, count: u32) -> u32 {
    let count = i64::from(count.max(1));
    u32::try_from((i64::from(value) + i64::from(steps)).rem_euclid(count)).unwrap_or(0)
}

/// A wheel of `rows`, an odd number of them, the chosen one in the middle,
/// named for a screen reader; `make` is given what a finger does to it.
#[must_use]
pub fn wheel<M: Clone + 'static>(
    name: impl Into<String>,
    rows: impl IntoIterator<Item = String>,
    make: impl Fn(Turn) -> M + 'static,
) -> Node<M> {
    let rows: Vec<String> = rows.into_iter().collect();
    let middle = rows.len() / 2;
    let row = |(at, words): (usize, String)| {
        let away = at.abs_diff(middle);
        if away == 0 {
            return Node::new("b").text(words);
        }
        let steps = i32::try_from(away).unwrap_or(0);
        let steps = if at < middle { -steps } else { steps };
        let row = Node::new("span").class_if("far", away > 1).text(words);
        row.on_tap(make(Turn::By(steps)))
    };
    let rows: Vec<_> = rows.into_iter().enumerate().map(row).collect();
    Node::new("x-wheel")
        .attr("aria-label", name)
        .children(rows)
        .on_point(move |at| make(at.map_or(Turn::End, Turn::At)))
}

/// Wheels side by side, `between` them, their chosen row on a wash.
#[must_use]
pub fn wheels<M>(between: &str, wheels: impl IntoIterator<Item = Node<M>>) -> Node<M> {
    let mut row = Node::new("x-wheels").child(Node::new("x-band"));
    for (at, wheel) in wheels.into_iter().enumerate() {
        let sign = (at > 0 && !between.is_empty()).then(|| Node::new("i").text(between));
        row = row.child_if(sign).child(wheel);
    }
    row
}

/// The numbers a wheel shows round `value` of `count`, two digits each,
/// `beside` of them on either side.
#[must_use]
pub fn round_of(value: u32, count: u32, beside: i32) -> Vec<String> {
    let number = |steps| {
        let number = turned(value, steps, count).to_string();
        if number.len() < 2 { ["0", &number].concat() } else { number }
    };
    (-beside..=beside).map(number).collect()
}

/// A hand of a clock, set on a wheel of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hand {
    Hour,
    Minute,
}

/// The fingers on the two wheels a time of day is set on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hands([Grip; 2]);

impl Hands {
    /// The time `minute`, in minutes since midnight, whose minutes go `step`
    /// by `step`, as `turn` of a hand's wheel turns it: each hand by itself.
    pub fn turned(&mut self, minute: u16, step: u16, (hand, turn): (Hand, Turn)) -> u16 {
        let step = step.max(1);
        let (hour, minutes) = (minute / 60, minute % 60 / step);
        let moved = |value: u16, steps, count: u16| {
            u16::try_from(turned(value.into(), steps, count.into())).unwrap_or(value)
        };
        match hand {
            Hand::Hour => moved(hour, self.0[0].steps(turn), 24) * 60 + minutes * step,
            Hand::Minute => hour * 60 + moved(minutes, self.0[1].steps(turn), 60 / step) * step,
        }
    }
}

/// The two wheels a time of day is set on, the hours' and the minutes', named
/// `names`; the minutes go `step` by `step`, and `beside` of each are seen on
/// either side of the chosen one.
#[must_use]
pub fn time_wheels<M: Clone + 'static>(
    minute: u16,
    (step, beside): (u16, i32),
    (hours, minutes): (impl Into<String>, impl Into<String>),
    make: impl Fn(Hand, Turn) -> M + Clone + 'static,
) -> Node<M> {
    let step = step.max(1);
    let around = |value: u16, count: u16, each: u32| {
        let number = |steps| turned(value.into(), steps, count.into()) * each;
        (-beside..=beside).map(|steps| format!("{:02}", number(steps))).collect::<Vec<_>>()
    };
    let (hour, turn) = (around(minute / 60, 24, 1), make.clone());
    let hour = wheel(hours, hour, move |turned| turn(Hand::Hour, turned));
    let minute = around(minute % 60 / step, 60 / step, step.into());
    let minute = wheel(minutes, minute, move |turned| make(Hand::Minute, turned));
    wheels(COLON, [hour, minute])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_finger_going_up_turns_a_wheel_on_a_row_at_a_time() {
        let mut grip = Grip::default();
        assert_eq!(grip.steps(Turn::At(0.8)), 0, "put down");
        assert_eq!(grip.steps(Turn::At(0.7)), 0, "half a row");
        assert_eq!(grip.steps(Turn::At(0.55)), 1);
        assert_eq!(grip.steps(Turn::At(0.15)), 2, "from where the first step left it");
        assert_eq!(grip.steps(Turn::At(0.45)), -1, "down, back");
        assert_eq!(grip.steps(Turn::End), 0);
        assert_eq!(grip.steps(Turn::At(0.1)), 0, "a finger put down anew");
        assert_eq!(grip.steps(Turn::By(-2)), -2, "a tap two rows up");
    }

    #[test]
    fn a_wheel_goes_round() {
        assert_eq!(turned(23, 1, 24), 0);
        assert_eq!(turned(0, -1, 60), 59);
        assert_eq!(round_of(0, 24, 2), ["22", "23", "00", "01", "02"]);
    }

    #[test]
    fn a_time_is_set_a_hand_at_a_time_each_going_round_by_itself() {
        let mut hands = Hands::default();
        let mut set = |minute, step, hand, by| hands.turned(minute, step, (hand, Turn::By(by)));
        assert_eq!(set(23 * 60 + 55, 5, Hand::Minute, 1), 23 * 60, "its hour stays");
        assert_eq!(set(23 * 60 + 55, 5, Hand::Hour, 1), 55);
        assert_eq!(set(7 * 60, 1, Hand::Minute, -1), 7 * 60 + 59);
    }

    #[test]
    fn a_times_wheels_show_the_minutes_it_may_be_set_to() {
        let wheels = time_wheels(9 * 60 + 55, (5, 1), ("Hour", "Minute"), |hand, _| hand);
        let said = |at: usize| -> Vec<_> {
            wheels.children[at].children.iter().filter_map(|row| row.text.as_deref()).collect()
        };
        assert_eq!((said(1), said(3)), (vec!["08", "09", "10"], vec!["50", "55", "00"]));
    }
}
