//! Calls as the preview has them (`rtc`): the lines are real, their sound
//! is not. The microphone hums, as the one that records does, nothing is
//! played, and the log says how loud the other was heard; what is seen is
//! drawn (`pictures`). Who it rings for the log says too.

mod pictures;

use std::f32::consts::TAU;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use apphost::{App, FRAME, Ring, VOICE_RATE, Voice};

use self::pictures::Pictures;
use crate::log::{Log, Source};

/// The hum, and how it comes and goes: a steady one would be taken for the
/// room's own noise.
const PITCH: f32 = 180.0;
const SWELLS: f32 = 3.0;
const LOUD: f32 = 0.2;
/// How long a frame of sound is.
const TICK: Duration = Duration::from_millis(20);

/// How a line's sound went.
struct Heard {
    seconds: u64,
    /// How loud the other was at most, of 100.
    loudest: u32,
}

/// The app's call, and who it rings for.
#[derive(Default)]
pub struct Calling {
    going: Option<Receiver<Heard>>,
    ringing: Option<Ring>,
    /// What is seen in it.
    pub pictures: Pictures,
}

impl Calling {
    /// What `app` does with its lines followed.
    pub fn answer(&mut self, app: &App, log: &mut Log) {
        if let Some(heard) = self.going.as_ref().and_then(|going| going.try_recv().ok()) {
            self.going = None;
            let Heard { seconds, loudest } = heard;
            log.push(Source::App, format!("call: over in {seconds} s, heard at {loudest} of 100"));
        }
        if self.going.is_none()
            && let Some(voice) = app.voice()
        {
            let (say, heard) = channel();
            let thread = std::thread::Builder::new().name("call".to_owned());
            let speaking = thread.spawn(move || _ = say.send(speak(&voice)));
            if speaking.is_ok() {
                self.going = Some(heard);
                log.push(Source::App, "call: the voices go (a hum for the microphone's)");
            }
        }
        let ringing = app.ringing();
        if ringing != self.ringing.as_ref() {
            let said = ringing.map(|ring| format!("call: rings for {}", ring.name));
            log.push(Source::App, said.unwrap_or_else(|| "call: rings no more".to_owned()));
            self.ringing = ringing.cloned();
        }
    }
}

/// The hum said on a line, and the other heard, until it is over.
fn speak(voice: &Voice) -> Heard {
    let (began, mut at, mut loudest) = (Instant::now(), 0, 0);
    while voice.is_connected() {
        voice.hear(&hum(at));
        let mut heard = [0; FRAME];
        voice.play(&mut heard);
        let loud = heard.iter().map(|sample| u32::from(sample.unsigned_abs())).max();
        loudest = loudest.max(loud.unwrap_or(0) * 100 / u32::from(i16::MAX.unsigned_abs()));
        at += FRAME;
        let next = began + TICK * u32::try_from(at / FRAME).unwrap_or(u32::MAX);
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
    Heard { seconds: began.elapsed().as_secs(), loudest }
}

/// A frame of the hum, from its sample `at` on.
fn hum(at: usize) -> Vec<i16> {
    let sample = |at: usize| {
        let turn = at as f32 / VOICE_RATE as f32 * TAU;
        let swell = (turn * SWELLS).sin().max(0.0);
        ((turn * PITCH).sin() * swell * LOUD * f32::from(i16::MAX)) as i16
    };
    (at..at + FRAME).map(sample).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hum_goes_on_from_frame_to_frame_and_is_not_loud() {
        let frames: Vec<i16> = (0..50).flat_map(|nth| hum(nth * FRAME)).collect();
        assert_eq!(frames.len(), VOICE_RATE as usize);
        let leaps = frames.windows(2).map(|pair| (pair[1] - pair[0]).unsigned_abs());
        assert!(leaps.max().unwrap() < 400);
        assert!((5000..7000).contains(&frames.iter().map(|it| it.unsigned_abs()).max().unwrap()));
    }
}
