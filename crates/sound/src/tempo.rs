//! Sound played quicker or slower at its own pitch, as a messenger plays a
//! voice at one and a half: overlapping windows of it are laid nearer to one
//! another or farther, each moved a little to where it goes on best from the
//! one before (WSOLA). At its own speed it is given as it came.

use std::collections::VecDeque;

use crate::RATE;

/// A frame of sound: its left and its right.
type Frame = [i16; 2];

/// The frames given at a time, in which one window fades into the next:
/// 15 ms, more than a deep voice's period.
const STEP: usize = RATE as usize * 15 / 1000;
/// How far to each side of its place a window is looked for: 8 ms, so that
/// a deep voice's whole period is among them.
const LOOK: usize = RATE as usize * 8 / 1000;
/// Every how many frames the first look is, before one at each.
const COARSE: usize = 4;
/// The slowest and the quickest, in percent.
const SPEEDS: (u32, u32) = (50, 200);

/// Sound on its way through: given as it is to be played, `percent` as
/// quick as it came.
pub struct Tempo {
    percent: u32,
    /// What came and is needed still, and where in it the next window
    /// belongs.
    came: Vec<Frame>,
    next: f64,
    /// Where in it what was given last goes on; none before the first.
    goes_on: Option<usize>,
    given: VecDeque<Frame>,
    /// How much of `came` is sound: past that is the silence after its end.
    ended: Option<usize>,
}

impl Tempo {
    /// Sound at `percent` of its own speed, from half to twice.
    #[must_use]
    pub fn new(percent: u32) -> Self {
        let percent = percent.clamp(SPEEDS.0, SPEEDS.1);
        let (came, given) = (Vec::new(), VecDeque::new());
        Self { percent, came, next: 0.0, goes_on: None, given, ended: None }
    }

    /// From here on `percent` as quick, without a break.
    pub fn set(&mut self, percent: u32) {
        self.percent = percent.clamp(SPEEDS.0, SPEEDS.1);
    }

    /// `frames` more of the sound; none when it ended.
    pub fn push(&mut self, frames: &[Frame]) {
        if self.ended.is_some() {
            return;
        }
        if frames.is_empty() {
            self.ended = Some(self.came.len());
            self.came.resize(self.came.len() + 2 * STEP + 2 * LOOK, [0; 2]);
        }
        self.came.extend_from_slice(frames);
    }

    /// The next `frames` of it; fewer when more has to come first, or it
    /// ended.
    pub fn take(&mut self, frames: usize) -> Vec<Frame> {
        while self.given.len() < frames && self.step() {}
        let there = self.given.len().min(frames);
        self.given.drain(..there).collect()
    }

    /// How many frames of what came were not given yet.
    #[must_use]
    pub fn behind(&self) -> usize {
        let waits = self.given.len() * self.percent as usize / 100;
        let end = self.ended.unwrap_or(self.came.len());
        end.saturating_sub(self.next as usize) + waits
    }

    /// The next window laid over the end of the one before; whether enough
    /// came for it.
    fn step(&mut self) -> bool {
        let place = self.next as usize;
        let over = self.ended.is_some_and(|end| place >= end);
        if over || self.came.len() < place + LOOK + 2 * STEP {
            return false;
        }
        let window = self.goes_on.map_or(place, |goes_on| self.best(goes_on, place));
        let before = self.goes_on.unwrap_or(place);
        let fades = |at: usize| faded(self.came[before + at], self.came[window + at], at);
        self.given.extend((0..STEP).map(fades));
        self.goes_on = Some(window + STEP);
        self.next += STEP as f64 * f64::from(self.percent) / 100.0;
        self.let_go();
        true
    }

    /// Where the sound goes on best from `goes_on`, near `place`: first
    /// looked for here and there, then at each frame about the best.
    fn best(&self, goes_on: usize, place: usize) -> usize {
        let near = |places: &mut dyn Iterator<Item = usize>, every: usize| {
            let alike = |at: usize| self.alike(goes_on, at, every);
            places.map(|at| (at, alike(at))).max_by(|one, other| one.1.total_cmp(&other.1))
        };
        // Its own speed: it simply goes on.
        if goes_on == place {
            return place;
        }
        let first = near(&mut (place.saturating_sub(LOOK)..=place + LOOK).step_by(COARSE), COARSE);
        let first = first.map_or(place, |(at, _)| at);
        let about = first.saturating_sub(COARSE - 1)..=(first + COARSE - 1).min(place + LOOK);
        near(&mut about.into_iter(), 1).map_or(first, |(at, _)| at)
    }

    /// How alike the sound is at `one` and at `other`, every so many frames
    /// compared: 1 for the same, however loud.
    fn alike(&self, one: usize, other: usize, every: usize) -> f32 {
        let both = |frame: &Frame| f32::from(frame[0]) + f32::from(frame[1]);
        let (mut product, mut energy) = (0.0, 1.0);
        let frames = self.came[one..one + STEP].iter().zip(&self.came[other..other + STEP]);
        for (one, other) in frames.step_by(every) {
            let (one, other) = (both(one), both(other));
            product += one * other;
            energy += other * other;
        }
        product / energy.sqrt()
    }

    /// What came and is not needed any more let go of.
    fn let_go(&mut self) {
        let first = (self.next as usize).saturating_sub(LOOK);
        let past = self.goes_on.map_or(first, |goes_on| goes_on.min(first)).min(self.came.len());
        // Not at each step: what stays is moved.
        if past < STEP * 8 {
            return;
        }
        self.came.drain(..past);
        self.next -= past as f64;
        self.goes_on = self.goes_on.map(|goes_on| goes_on - past);
        self.ended = self.ended.map(|end| end.saturating_sub(past));
    }
}

/// `one` fading into `other`, frame `at` of a step.
fn faded(one: Frame, other: Frame, at: usize) -> Frame {
    let there = at as f32 / STEP as f32;
    std::array::from_fn(|side| {
        let (one, other) = (f32::from(one[side]), f32::from(other[side]));
        (one + (other - one) * there) as i16
    })
}

#[cfg(test)]
pub mod tests {
    use std::f32::consts::TAU;

    use super::*;

    /// A hum of `samples` at `hertz`, of one channel.
    pub fn hum(hertz: f32, samples: usize) -> Vec<i16> {
        let turn = |at: usize| (at as f64 * f64::from(hertz) / f64::from(RATE)).fract() as f32;
        (0..samples).map(|at| ((turn(at) * TAU).sin() * 9_000.0) as i16).collect()
    }

    /// How high a hum is, in hertz: how often it goes up through silence.
    pub fn pitch(samples: &[i16]) -> f32 {
        let rises = samples.windows(2).filter(|two| two[0] < 0 && two[1] >= 0).count();
        rises as f32 * RATE as f32 / samples.len() as f32
    }

    /// `sound` through a tempo of `percent`, as a speaker asks for it.
    fn played(sound: &[Frame], percent: u32) -> Vec<Frame> {
        let mut tempo = Tempo::new(percent);
        let mut pieces = sound.chunks(960);
        let mut out = Vec::new();
        loop {
            let period = tempo.take(960);
            out.extend_from_slice(&period);
            if period.len() == 960 {
                continue;
            }
            match pieces.next() {
                Some(piece) => tempo.push(piece),
                None if tempo.ended.is_none() => tempo.push(&[]),
                None => return out,
            }
        }
    }

    fn stereo(samples: &[i16]) -> Vec<Frame> {
        samples.iter().map(|sample| [*sample, sample / 2]).collect()
    }

    #[test]
    fn a_hum_twice_as_quick_is_half_as_long_and_as_high() {
        let sound = stereo(&hum(130.0, RATE as usize * 2));
        for (percent, seconds) in [(200, 1.0), (150, 4.0 / 3.0), (75, 8.0 / 3.0)] {
            let played = played(&sound, percent);
            let lasts = played.len() as f32 / RATE as f32;
            assert!((lasts - seconds).abs() < 0.04, "at {percent}: {lasts} s");
            let left: Vec<i16> = played.iter().map(|frame| frame[0]).collect();
            assert!((pitch(&left) - 130.0).abs() < 4.0, "at {percent}: {} Hz", pitch(&left));
            let jump = left.windows(2).map(|two| two[0].abs_diff(two[1])).max();
            assert!(jump < Some(400), "at {percent}: it goes on smoothly, not by {jump:?}");
        }
    }

    #[test]
    fn at_its_own_speed_it_is_as_it_came() {
        let sound = stereo(&hum(301.0, 30_000));
        let played = played(&sound, 100);
        assert_eq!(played[..sound.len()], sound);
        assert!(played[sound.len()..].iter().all(|frame| *frame == [0; 2]));
    }

    #[test]
    fn how_far_it_is_behind_is_known_and_its_speed_changes_on_the_way() {
        let sound = stereo(&hum(220.0, 48_000));
        let mut tempo = Tempo::new(200);
        tempo.push(&sound);
        let given = tempo.take(9_600).len();
        assert_eq!(given, 9_600);
        let past = sound.len() - tempo.behind();
        assert!(past.abs_diff(19_200) < STEP * 2, "twice as far as was given: {past}");
        tempo.set(100);
        tempo.take(9_600);
        let past = sound.len() - tempo.behind();
        assert!(past.abs_diff(28_800) < STEP * 2, "{past}");
        assert_eq!(Tempo::new(900).percent, 200);
    }
}
