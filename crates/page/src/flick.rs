//! A page flicked: a finger that scrolled it and let go while moving leaves
//! it moving on, slowing as a phone's page slows, until it stops or meets
//! its end. Its pace is read from the finger's last moves; each frame then
//! says how far the page goes, for its owner to scroll it, in the units the
//! moves were told in.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// The moves the pace is read from: those of the last moment before the
/// finger let go.
const PACED: Duration = Duration::from_millis(100);
/// How quickly it slows: its pace falls to about a third each this long
/// (the kinetic scrolling of phones' pages).
const SLOWING: Duration = Duration::from_millis(325);
/// The slowest it goes on at, and the fastest it starts at, in the page's
/// pixels a second.
const SLOWEST: f32 = 30.0;
const FASTEST: f32 = 8000.0;
/// How often it moves: a frame of a 120 Hz screen.
const FRAME: Duration = Duration::from_millis(8);
/// How long before a move told the finger began it: as often as a screen
/// tells of a finger.
const TOLD: Duration = Duration::from_millis(8);
/// The most moves kept.
const KEPT: usize = 16;

/// A page that may be flicked: the finger's last moves, then its moving on.
#[derive(Clone, Debug, Default)]
pub struct Flick {
    moves: VecDeque<(Instant, (f32, f32))>,
    moving: Option<Moving>,
}

/// A page moving on: where its owner scrolls it, its pace, when it last moved.
#[derive(Clone, Copy, Debug)]
struct Moving {
    at: (f32, f32),
    pace: (f32, f32),
    last: Instant,
}

impl Flick {
    /// A finger put down: what moves stops, and its moves are new.
    pub fn stop(&mut self) {
        self.moves.clear();
        self.moving = None;
    }

    /// The finger scrolled the page by `by` at `now`.
    pub fn moved(&mut self, by: (f32, f32), now: Instant) {
        if self.moves.len() == KEPT {
            self.moves.pop_front();
        }
        self.moves.push_back((now, by));
    }

    /// The finger let go at `now`, over `at`, `scale` of the moves' units a
    /// pixel of the page's: the page moves on at the pace of its last
    /// moves, if it was moving fast enough. Whether it does.
    pub fn released(&mut self, at: (f32, f32), now: Instant, scale: f32) -> bool {
        let recent = self.moves.iter().filter(|(when, _)| now.duration_since(*when) <= PACED);
        let (moved, first) = recent.fold(((0.0, 0.0), now), |((x, y), first), (when, by)| {
            ((x + by.0, y + by.1), first.min(*when))
        });
        self.moves.clear();
        // The time the moves took: from the first's start, before it was told.
        let took = (now.duration_since(first) + TOLD).as_secs_f32();
        let pace = (moved.0 / took, moved.1 / took);
        let speed = pace.0.hypot(pace.1) / scale.max(f32::EPSILON);
        self.moving = (speed >= SLOWEST * 4.0).then(|| {
            let cut = (FASTEST / speed).min(1.0);
            Moving { at, pace: (pace.0 * cut, pace.1 * cut), last: now }
        });
        self.moving.is_some()
    }

    /// The page moved on to `now`: how far, and where its owner scrolls it;
    /// none once it stopped. `scale` as in [`Flick::released`].
    pub fn step(&mut self, now: Instant, scale: f32) -> Option<((f32, f32), (f32, f32))> {
        let moving = self.moving.as_mut()?;
        let dt = now.saturating_duration_since(moving.last).as_secs_f32();
        moving.last = now;
        let by = (moving.pace.0 * dt, moving.pace.1 * dt);
        let slowed = (-dt / SLOWING.as_secs_f32()).exp();
        moving.pace = (moving.pace.0 * slowed, moving.pace.1 * slowed);
        let at = moving.at;
        if moving.pace.0.hypot(moving.pace.1) / scale.max(f32::EPSILON) < SLOWEST {
            self.moving = None;
        }
        Some((by, at))
    }

    /// When it next moves, while it moves.
    #[must_use]
    pub fn next_frame(&self) -> Option<Instant> {
        self.moving.map(|moving| moving.last + FRAME)
    }

    /// Whether it is moving on.
    #[must_use]
    pub fn is_moving(&self) -> bool {
        self.moving.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A finger moving 20 units up every frame for `frames` frames from
    /// `start`, and when it is done.
    fn swiped(flick: &mut Flick, start: Instant, frames: u32) -> Instant {
        for frame in 1..=frames {
            flick.moved((0.0, 20.0), start + FRAME * frame);
        }
        start + FRAME * frames
    }

    #[test]
    fn a_quick_swipe_moves_on_slowing_and_stops() {
        let (mut flick, start) = (Flick::default(), Instant::now());
        let end = swiped(&mut flick, start, 6);
        assert!(flick.released((5.0, 5.0), end, 1.0));
        let (mut now, mut gone, mut last_step) = (end, 0.0, f32::MAX);
        while let Some(((_, by), at)) = flick.step(now + FRAME, 1.0) {
            now += FRAME;
            assert_eq!(at, (5.0, 5.0));
            assert!(by > 0.0 && by <= last_step, "slowing: {by} after {last_step}");
            (gone, last_step) = (gone + by, by);
            assert!(flick.next_frame().is_none_or(|next| next == now + FRAME));
        }
        // About its pace (20 a frame, 2500 a second) times its slowing.
        assert!((500.0..900.0).contains(&gone), "{gone}");
        assert!(!flick.is_moving());
    }

    #[test]
    fn a_finger_that_stopped_before_letting_go_leaves_the_page_still() {
        let (mut flick, start) = (Flick::default(), Instant::now());
        let end = swiped(&mut flick, start, 6);
        assert!(!flick.released((0.0, 0.0), end + PACED * 2, 1.0));
        assert_eq!(flick.step(end + PACED * 3, 1.0), None);
    }

    #[test]
    fn a_slow_drag_does_not_fling_and_a_press_stops_a_fling() {
        let (mut flick, start) = (Flick::default(), Instant::now());
        flick.moved((0.0, 0.5), start + FRAME);
        assert!(!flick.released((0.0, 0.0), start + FRAME, 1.0), "too slow");
        let end = swiped(&mut flick, start, 4);
        assert!(flick.released((0.0, 0.0), end, 1.0));
        flick.stop();
        assert_eq!(flick.next_frame(), None);
    }

    #[test]
    fn its_pace_is_in_the_page_s_pixels_whatever_the_canvas_scale() {
        let (mut flick, start) = (Flick::default(), Instant::now());
        flick.moved((0.0, 1.0), start + FRAME);
        let end = start + FRAME;
        // 1 canvas pixel a frame is fast enough at a scale of 1, not at 3.
        assert!(!flick.clone().released((0.0, 0.0), end, 3.0));
        assert!(flick.released((0.0, 0.0), end, 0.05));
    }
}
