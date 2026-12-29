//! A page turned back by a finger: what listens for that (`turn`) goes to
//! the right with one moved there, from over the page it was opened on, as
//! a phone's pages do.
//!
//! The app is told as it `begins`, and gives the page the very look it has
//! when Back takes it off: an animation of its own to the right. The page's
//! time is then given it as the finger goes, so that all that began with
//! that animation (what dims the page under it, that page coming from aside)
//! is as far on as the finger is. Let go past a third of its way, or fast
//! enough, it goes on as pages do, and the app is told `away`: it is gone.
//! Else it goes back where it was, and the app is told `back`: to take that
//! look off. Where nothing moves by itself only `away` is told.

use std::time::{Duration, Instant};

use bek_dom::{Document, NodeId, Turn, Turned};

/// How far a finger goes before the page goes with it, in the page's
/// pixels (four millimetres), and how many times farther than up or down.
const BEGINS: f32 = 25.0;
const LEVEL: f32 = 3.0;
/// The part of its width a page is moved to be turned, and the pace of a
/// finger, in its pixels a second, that turns it however far it went.
const SHARE: f32 = 1.0 / 3.0;
const FAST: f32 = 1270.0;
/// How long all of its way takes a page let go, on or back, and the least
/// that a part of it does, in milliseconds.
const AWAY: (f32, f32) = (200.0, 50.0);
const BACK: (f32, f32) = (320.0, 120.0);
/// How long an app has to answer what it is told.
const ANSWERS: Duration = Duration::from_millis(250);
/// How soon a finger's earlier moves count no more for its pace, how long
/// it takes to stop, and how long it takes to tell of a move.
const FADES: f32 = 0.04;
const STOPS: Duration = Duration::from_millis(100);
const TOLD: Duration = Duration::from_millis(8);

/// A finger moved sideways on a page that it may turn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Finger {
    page: NodeId,
    /// How far it went since it was put down, right and down.
    gone: (f32, f32),
    /// How far to the right it was as the page began to go with it.
    from: Option<f32>,
    pace: Pace,
}

impl Finger {
    pub(crate) fn on(page: NodeId) -> Self {
        Self { page, gone: (0.0, 0.0), from: None, pace: Pace::default() }
    }

    /// It moved by `by` of the page's pixels; whether the page is moved.
    pub(crate) fn moved(&mut self, document: &mut Document, by: (f32, f32), now: Instant) -> bool {
        self.gone = (self.gone.0 + by.0, self.gone.1 + by.1);
        let (right, down) = self.gone;
        if let Some(from) = self.from {
            self.pace.moved(by, now);
            if let Some(turn) = document.turn.as_mut().filter(|turn| turn.element == self.page) {
                turn.moved = (right - from).max(0.0);
            }
            return true;
        }
        if right < BEGINS || right < LEVEL * down.abs() {
            return false;
        }
        self.from = Some(right);
        document.turn = Some(Turn { element: self.page, moved: 0.0, lifted: None });
        true
    }

    /// It is lifted, or `taken` from the page, which then goes back; whether
    /// the page is moved.
    pub(crate) fn lifted(self, document: &mut Document, taken: bool, now: Instant) -> bool {
        let width = document.last_layout().and_then(|layout| layout.rect_of(self.page));
        let width = width.map_or(f32::MAX, |rect| rect.w);
        let (right, down) = self.pace.at(now);
        let fast = right >= FAST && right >= down.abs();
        let Some(turn) = document.turn.as_mut().filter(|_| self.from.is_some()) else {
            return false;
        };
        turn.lifted = Some(!taken && (fast || turn.moved >= width * SHARE));
        true
    }
}

/// How fast a finger goes: its moves over the time they took, the earlier
/// ones less and less.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Pace {
    last: Option<Instant>,
    way: (f32, f32),
    took: f32,
}

impl Pace {
    pub(crate) fn moved(&mut self, by: (f32, f32), now: Instant) {
        let took = self.last.map_or(TOLD, |last| now.saturating_duration_since(last));
        let took = took.as_secs_f32();
        let left = (-took / FADES).exp();
        self.way = (self.way.0 * left + by.0, self.way.1 * left + by.1);
        self.took = self.took * left + took;
        self.last = Some(now);
    }

    /// Right and down, in pixels a second, as it is let go at `now`.
    pub(crate) fn at(&self, now: Instant) -> (f32, f32) {
        let goes = self.last.is_some_and(|last| now.saturating_duration_since(last) < STOPS);
        if !goes || self.took <= 0.0 {
            return (0.0, 0.0);
        }
        (self.way.0 / self.took, self.way.1 / self.took)
    }
}

/// The page being turned, between the finger, which says how far
/// ([`Document::turn`]), and its app, which is told and gives it its look.
#[derive(Clone, Debug, Default)]
pub struct Turning {
    /// The page whose app was told that it begins, and when it was.
    begun: Option<(NodeId, Instant)>,
    /// Its way once it is let go.
    goes: Option<Goes>,
    /// When the app was told that it is back.
    back: Option<Instant>,
}

impl Turning {
    /// The moment to draw the page at, by its clock, while a finger, or the
    /// way it was let go, says so; none while its time is its own.
    pub fn moment(
        &mut self,
        document: &mut Document,
        now: Instant,
        pace: Option<f32>,
    ) -> Option<Duration> {
        let turn = document.turn?;
        let Some(pace) = pace else {
            self.unseen(document, turn);
            return None;
        };
        if self.begun.is_none_or(|(page, _)| page != turn.element) {
            *self = Self { begun: Some((turn.element, now)), ..Self::default() };
            document.dispatch("turn", turn.element, "begins", 0.0, 0.0);
            if let Some(field) = document.focused {
                document.user_blur(field);
            }
        }
        let Some(turned) = document.turned(turn.element, turn.moved) else {
            self.unanswered(document, turn, now);
            return None;
        };
        let Some(away) = turn.lifted else {
            return Some(turned.now);
        };
        let from = turn.moved.min(turned.far);
        let goes = *self.goes.get_or_insert_with(|| Goes::new((from, turned.far), away, now, pace));
        match goes.at(now) {
            Some(moved) => document.turned(turn.element, moved).map(|turned| turned.now),
            None => Some(self.over(document, (turn, turned), now)),
        }
    }

    /// The page at the end of its way, on or back: the app told, and what
    /// moment it is then. Back, it waits there for the app to take off the
    /// look that would have it go again.
    fn over(
        &mut self,
        document: &mut Document,
        (turn, turned): (Turn, Turned),
        now: Instant,
    ) -> Duration {
        if turn.lifted == Some(true) {
            self.end(document, turn, "away");
            return turned.ends;
        }
        if self.back.is_none() {
            document.dispatch("turn", turn.element, "back", 0.0, 0.0);
        }
        let told = *self.back.get_or_insert(now);
        if now.saturating_duration_since(told) >= ANSWERS {
            document.turn = None;
        }
        turned.began
    }

    /// No animation takes the page there: its app has not answered yet, or
    /// has taken it off, or gives it none. Let go, it is told what became of
    /// it without one, once it had its time to answer.
    fn unanswered(&mut self, document: &mut Document, turn: Turn, now: Instant) {
        let waits = self.begun.is_some_and(|(_, told)| {
            self.goes.is_none() && now.saturating_duration_since(told) < ANSWERS
        });
        match turn.lifted {
            Some(away) if !waits => {
                if self.back.is_some() {
                    document.turn = None;
                    *self = Self::default();
                } else {
                    self.end(document, turn, if away { "away" } else { "back" });
                }
            }
            _ => {}
        }
    }

    /// The same where nothing is seen to move: what the finger did is told
    /// once it is lifted, and nothing before that.
    fn unseen(&mut self, document: &mut Document, turn: Turn) {
        match turn.lifted {
            Some(true) => self.end(document, turn, "away"),
            Some(false) if self.begun.is_some() => self.end(document, turn, "back"),
            Some(false) => document.turn = None,
            None => {}
        }
    }

    fn end(&mut self, document: &mut Document, turn: Turn, how: &str) {
        document.dispatch("turn", turn.element, how, 0.0, 0.0);
        document.turn = None;
        *self = Self::default();
    }
}

/// Whether a page, just drawn at `moment` of its clock, is to be drawn again
/// at once as it is turned: it goes on, or the finger is elsewhere; none
/// while its time is its own.
pub fn draws(document: &Document, moment: Duration) -> Option<bool> {
    let turn = document.turn?;
    if turn.lifted.is_some() {
        return Some(true);
    }
    let turned = document.turned(turn.element, turn.moved)?;
    Some(turned.now != moment)
}

/// A page let go: it goes on to where it ends, or back, fast at first and
/// slowing.
#[derive(Clone, Copy, Debug)]
struct Goes {
    from: f32,
    to: f32,
    began: Instant,
    takes: Duration,
}

impl Goes {
    fn new((from, far): (f32, f32), away: bool, now: Instant, pace: f32) -> Self {
        let (to, (whole, least)) = if away { (far, AWAY) } else { (0.0, BACK) };
        let millis = (whole * (to - from).abs() / far).max(least) * pace;
        Self { from, to, began: now, takes: Duration::from_micros((millis * 1000.0) as u64) }
    }

    /// How far the page is; none once it is there.
    fn at(&self, now: Instant) -> Option<f32> {
        let gone = now.saturating_duration_since(self.began);
        if gone >= self.takes {
            return None;
        }
        let left = 1.0 - gone.as_secs_f32() / self.takes.as_secs_f32();
        Some(self.to + (self.from - self.to) * left.powi(3))
    }
}

#[cfg(test)]
mod tests;
