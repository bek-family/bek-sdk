//! What the microphone hears made fit for the other: what they said
//! themselves, come back through the speaker, taken out, the room's hum
//! too, and a quiet voice raised, as WebRTC does it.

use sonora::config::{
    AdaptiveDigital, EchoCanceller, GainController2, HighPassFilter, NoiseSuppression,
};
use sonora::{AudioProcessing, Config, StreamConfig};

use crate::RATE;

/// It is done 10 ms at a time.
pub const PIECE: usize = RATE as usize / 100;

pub struct Echo {
    processing: AudioProcessing,
}

impl Echo {
    pub fn new() -> Self {
        let config = Config {
            high_pass_filter: Some(HighPassFilter::default()),
            echo_canceller: Some(EchoCanceller::default()),
            noise_suppression: Some(NoiseSuppression::default()),
            gain_controller2: Some(GainController2 {
                adaptive_digital: Some(AdaptiveDigital::default()),
                ..GainController2::default()
            }),
            ..Config::default()
        };
        let mono = StreamConfig::new(RATE, 1);
        let builder = AudioProcessing::builder().config(config);
        Self { processing: builder.capture_config(mono).render_config(mono).build() }
    }

    /// `samples` are about to be heard from the speaker.
    pub fn said(&mut self, samples: &[i16]) {
        for piece in samples.as_chunks::<PIECE>().0 {
            // What it would make of them for the speaker is not wanted.
            let mut left = [0; PIECE];
            _ = self.processing.process_render_i16(piece, &mut left);
        }
    }

    /// `samples` that the microphone heard, without what was `said`.
    pub fn heard(&mut self, samples: &mut [i16]) {
        for piece in samples.as_chunks_mut::<PIECE>().0 {
            let raw = *piece;
            if self.processing.process_capture_i16(&raw, piece).is_err() {
                *piece = raw;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Something like speech: a voice's pitch, in syllables.
    fn speech(at: usize, pitch: f32) -> i16 {
        let time = at as f32 / RATE as f32;
        let syllable = (time * 4.0 * std::f32::consts::PI).sin().max(0.0);
        let tone = |nth: f32| (time * pitch * nth * std::f32::consts::TAU).sin() / nth;
        ((tone(1.0) + tone(2.0) + tone(3.0)) * syllable * 6000.0) as i16
    }

    fn power(samples: &[i16]) -> f64 {
        let sum: f64 = samples.iter().map(|sample| f64::from(*sample).powi(2)).sum();
        sum / samples.len() as f64
    }

    /// Four seconds in which the other speaks and is heard back a little
    /// later, softer, with `own` said near the phone: what goes to them, the
    /// last second of it.
    fn passed(own: impl Fn(usize) -> i16) -> Vec<i16> {
        let (mut echo, mut out) = (Echo::new(), Vec::new());
        let later = 60 * RATE as usize / 1000;
        for nth in 0..400 {
            let from = nth * PIECE;
            let said: Vec<i16> = (from..from + PIECE).map(|at| speech(at, 180.0)).collect();
            echo.said(&said);
            let back = |at: usize| at.checked_sub(later).map_or(0, |at| speech(at, 180.0) / 3);
            let mut heard: Vec<i16> = (from..from + PIECE).map(|at| back(at) + own(at)).collect();
            echo.heard(&mut heard);
            out.extend(heard);
        }
        out.split_off(300 * PIECE)
    }

    #[test]
    fn the_other_does_not_hear_themselves_and_hears_who_speaks_here() {
        let back: Vec<i16> = (0..RATE as usize).map(|at| speech(at, 180.0) / 3).collect();
        let left = passed(|_| 0);
        assert!(power(&left) < power(&back) / 100.0, "{} of {}", power(&left), power(&back));
        let own = passed(|at| speech(at + RATE as usize / 4, 250.0));
        assert!(power(&own) > power(&left) * 50.0, "{} of {}", power(&own), power(&left));
    }
}
