//! What is seen in a call, as the preview has it: it has no camera and no
//! codec of a call's pictures, so that, as the other's come, someone drawn
//! is shown in their place, who moves a little; and the other is sent the
//! same one, still (`someone.vp8`), while the app has its camera on.

use std::time::{Duration, Instant};

use apphost::{App, CallFrame, CallPicture};

/// The one drawn, as the codec of calls has made it: a frame that stands
/// alone.
const SOMEONE: &[u8] = include_bytes!("someone.vp8");
const SIZE: (u32, u32) = (360, 640);
/// How often they are drawn, and sent.
const DRAWN: Duration = Duration::from_millis(100);
const SENT: Duration = Duration::from_secs(1);

/// The pictures of the app's call.
#[derive(Default)]
pub struct Pictures {
    call: Option<CallPicture>,
    /// Whether any of the other's came.
    came: bool,
    /// How many times they were drawn, and when they are again.
    nth: u32,
    drawn: Option<Instant>,
    sent: Option<Instant>,
}

impl Pictures {
    /// What is seen gone on with at `now`: whether the app's page shows
    /// something new.
    pub fn go_on(&mut self, app: &mut App, now: Instant) -> bool {
        let call = app.picture();
        if call != self.call {
            *self = Self { call, ..Self::default() };
        }
        let Some(call) = &self.call else {
            return false;
        };
        self.came |= std::iter::from_fn(|| call.next(Duration::ZERO)).count() > 0;
        if call.is_sent() && call.is_filmed() && self.sent.is_none_or(|at| at <= now) {
            let data = SOMEONE.to_vec();
            call.send(CallFrame { key: true, data, ..CallFrame::default() }, now);
            self.sent = Some(now + SENT);
        }
        let shows = self.came && call.is_taken() && app.sees_other();
        if !shows || self.drawn.is_some_and(|at| at > now) {
            return false;
        }
        let (width, height) = SIZE;
        app.put_other_frame(width, height, someone(self.nth));
        (self.nth, self.drawn) = (self.nth + 1, Some(now + DRAWN));
        true
    }

    /// When there is something to go on with.
    pub fn due(&self, now: Instant) -> Option<Instant> {
        self.call.as_ref().map(|_| self.drawn.map_or(now + DRAWN, |at| at.max(now)))
    }
}

/// Someone before a wall, a little further in how they sway each time.
fn someone(nth: u32) -> Vec<u8> {
    let (width, height) = SIZE;
    let sway = (nth as f32 / 12.0).sin() * 8.0;
    let middle = width as f32 / 2.0 + sway;
    let pixel = |x: u32, y: u32| {
        let (x, y) = (x as f32, y as f32);
        let light = 1.0 - y / height as f32 * 0.35;
        let round = |across: f32, down: f32, wide: f32, high: f32| {
            ((x - across) / wide).powi(2) + ((y - down) / high).powi(2) < 1.0
        };
        let colour = if round(middle, 268.0, 62.0, 78.0) && y > 222.0 {
            [226.0, 178.0, 142.0]
        } else if round(middle, 254.0, 74.0, 84.0) && y < 330.0 {
            [58.0, 42.0, 38.0]
        } else if round(middle, 660.0, 158.0, 290.0) {
            [52.0, 118.0, 132.0]
        } else {
            [214.0 * light, 202.0 * light, 186.0 * light]
        };
        let [red, green, blue] = colour.map(|channel| channel as u8);
        [red, green, blue, 255]
    };
    (0..height).flat_map(|y| (0..width).flat_map(move |x| pixel(x, y))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn someone_is_as_large_as_said_and_moves() {
        let [early, late] = [0, 9].map(someone);
        assert_eq!(early.len(), (SIZE.0 * SIZE.1 * 4) as usize);
        assert_ne!(early, late);
        assert_eq!(SOMEONE[0] & 1, 0, "the frame sent stands alone");
        let side = |at: usize| u32::from(SOMEONE[at]) | u32::from(SOMEONE[at + 1]) << 8;
        assert_eq!((side(6), side(8)), SIZE);
    }
}
