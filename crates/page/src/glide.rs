//! What a finger moved sideways, let go: it goes on to where it is swiped
//! to, or back, by itself, as a phone's pages do, fast at first and slowing.
//!
//! An element that says which ways it goes (`data-swipe-ways`: `left`,
//! `right`, both or none) has what comes in its place beside it, a tab
//! beside a tab: it goes the whole of its width, by a third of it or by a
//! finger fast enough, and is told of its swipe as it is there. The other
//! ways it follows a finger a third as far, and goes back. One that says
//! nothing, a row to be swiped away, is told as it is let go.

use std::time::{Duration, Instant};

use bek_dom::{Document, NodeId};

use crate::turn::Pace;

/// The part of its width an element is moved along to be swiped; less, and
/// it goes back.
const SHARE: f32 = 1.0 / 3.0;
/// The part of its width it is moved by a finger that is `FAST`, of the
/// page's pixels a second, to be swiped.
const LEAST: f32 = 0.03;
const FAST: f32 = 500.0;
/// How much less than the finger it goes the way there is nothing.
const HELD: f32 = 3.0;
/// How long the whole of its width takes it, and the least and the most any
/// part of it does, in milliseconds.
const WHOLE: f32 = 320.0;
const TAKES: (f32, f32) = (100.0, 260.0);

/// A finger that moves `element` sideways.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swiped {
    element: NodeId,
    /// How far the finger went, to the right, in the page's pixels.
    gone: f32,
    pace: Pace,
}

/// The way of a swipe, as it is told: `left` or `right`.
fn way(gone: f32) -> &'static str {
    if gone < 0.0 { "left" } else { "right" }
}

impl Swiped {
    pub(crate) fn on(element: NodeId) -> Self {
        Self { element, gone: 0.0, pace: Pace::default() }
    }

    /// The finger went `by` of the page's pixels: the element goes with it.
    pub(crate) fn moved(&mut self, document: &mut Document, by: f32, now: Instant) {
        self.gone += by;
        self.pace.moved((by, 0.0), now);
        document.shift = Some((self.element, self.at(document)));
    }

    /// Whether the element goes on the way it is moved, if it says which it
    /// goes.
    fn goes(&self, document: &Document) -> Option<bool> {
        let ways = document.get_attribute(self.element, "data-swipe-ways")?;
        Some(ways.split_whitespace().any(|each| each == way(self.gone)))
    }

    /// How far the element is.
    fn at(&self, document: &Document) -> f32 {
        if self.goes(document) == Some(false) { self.gone / HELD } else { self.gone }
    }

    fn width(&self, document: &Document) -> Option<f32> {
        let rect = document.last_layout()?.rect_of(self.element)?;
        (rect.w > 0.0).then_some(rect.w)
    }

    /// Let go where nothing moves by itself: swiped, if it went far enough a
    /// way it goes, and put back where it was either way.
    pub(crate) fn dropped(self, document: &mut Document) {
        document.shift = None;
        let far = self.width(document).is_some_and(|width| self.gone.abs() >= width * SHARE);
        if far && self.gone != 0.0 && self.goes(document) != Some(false) {
            document.dispatch("swipe", self.element, way(self.gone), 0.0, 0.0);
        }
    }

    /// Let go at `now`, each movement taking `pace` times as long as it
    /// does: how it goes on, if it does.
    pub(crate) fn let_go(self, document: &mut Document, now: Instant, pace: f32) -> Option<Glide> {
        let (Some(width), goes) = (self.width(document), self.goes(document)) else {
            self.dropped(document);
            return None;
        };
        let part = self.gone.abs() / width;
        if goes.is_none() && part >= SHARE {
            self.dropped(document);
            return None;
        }
        // How fast it goes the way it went.
        let speed = self.pace.at(now).0 * self.gone.signum();
        let enough = part >= SHARE && speed > -FAST || part > LEAST && speed > FAST;
        let on = goes == Some(true) && enough;
        let (from, to) = (self.at(document), if on { width * self.gone.signum() } else { 0.0 });
        let millis = ((to - from).abs() / width * WHOLE).clamp(TAKES.0, TAKES.1) * pace;
        let takes = Duration::from_micros((millis * 1000.0) as u64);
        let swiped = on.then(|| way(self.gone));
        Some(Glide { element: self.element, from, to, began: now, takes, swiped, told: false })
    }
}

/// An element let go, on its way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glide {
    element: NodeId,
    from: f32,
    to: f32,
    began: Instant,
    takes: Duration,
    /// The way it is swiped, to be told as it is there.
    swiped: Option<&'static str>,
    told: bool,
}

impl Glide {
    /// The element moved on to where it is at `now`; whether it goes on.
    /// Told that it was swiped, it stays where it is until its app has
    /// heard of it: what is there then takes its place.
    pub(crate) fn step(&mut self, document: &mut Document, now: Instant) -> bool {
        let gone = now.saturating_duration_since(self.began);
        if gone < self.takes {
            let left = 1.0 - gone.as_secs_f32() / self.takes.as_secs_f32();
            let at = self.to + (self.from - self.to) * left.powf(3.2);
            document.shift = Some((self.element, at));
            return true;
        }
        if let Some(way) = self.swiped.filter(|_| !self.told) {
            document.shift = Some((self.element, self.to));
            document.dispatch("swipe", self.element, way, 0.0, 0.0);
            self.told = true;
            return true;
        }
        if self.told && document.has_events() {
            return true;
        }
        document.shift = None;
        false
    }

    /// It is there at once.
    pub(crate) fn end(self, document: &mut Document) {
        document.shift = None;
        if let Some(way) = self.swiped.filter(|_| !self.told) {
            document.dispatch("swipe", self.element, way, 0.0, 0.0);
        }
    }
}
