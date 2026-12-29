//! How many bits a line's picture may have: from what the other says of how
//! it comes to them. At first enough for a clear one at once, unless the
//! network cannot; then as the network lets, by its own measure where the
//! other tells of each packet, else by how much is lost and how late it is.

use std::time::{Duration, Instant};

/// What a picture begins with, and the least it has while it begins, in
/// kbit/s; the least it ever has, and the most.
pub const BEGINS: u32 = 800;
const LEAST: u32 = 80;
pub const MOST: u32 = 1800;
/// How long it begins, unless the network is found to be poor.
const BEGINNING: Duration = Duration::from_secs(20);
/// Past these the network is poor: how much of what is sent is lost, and how
/// long it takes there and back.
const POOR_LOSS: f32 = 0.05;
const POOR_TRIP: Duration = Duration::from_millis(600);
/// Past this much lost it has less, and below this much more.
const MUCH: f32 = 0.10;
const LITTLE: f32 = 0.02;

pub struct Rate {
    begun: Option<Instant>,
    /// Whether it is past its beginning.
    settled: bool,
    kbits: f32,
    /// What the network was measured to carry, for both ways of knowing.
    measured: Option<u32>,
}

impl Rate {
    pub const fn new() -> Self {
        Self { begun: None, settled: false, kbits: BEGINS as f32, measured: None }
    }

    /// The other said how much of it was lost, of 1, and how long it took.
    pub fn heard(&mut self, lost: f32, trip: Option<Duration>, now: Instant) {
        let begun = *self.begun.get_or_insert(now);
        let late = trip.is_some_and(|trip| trip > POOR_TRIP);
        self.settled |= lost > POOR_LOSS || late || now.duration_since(begun) >= BEGINNING;
        if lost > MUCH || late {
            self.kbits *= 1.0 - (lost / 2.0).max(0.15);
        } else if lost < LITTLE {
            self.kbits = self.kbits * 1.08 + 5.0;
        }
        self.kbits = self.kbits.clamp(LEAST as f32, MOST as f32);
    }

    /// The network was measured to carry so many kbit/s.
    pub const fn measured(&mut self, kbits: u32) {
        self.measured = Some(kbits);
    }

    /// How many kbit/s it may have now.
    pub fn kbits(&self) -> u32 {
        // Some is left for the voice and for what is sent again.
        let carried = self.measured.map(|kbits| kbits * 9 / 10);
        let kbits = carried.unwrap_or(self.kbits as u32);
        kbits.clamp(if self.settled { LEAST } else { BEGINS }, MOST)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRIP: Option<Duration> = Some(Duration::from_millis(80));

    /// What it is after `seconds` more in which so much was lost.
    fn after(rate: &mut Rate, from: Instant, seconds: std::ops::Range<u64>, lost: f32) -> u32 {
        for second in seconds {
            rate.heard(lost, TRIP, from + Duration::from_secs(second));
        }
        rate.kbits()
    }

    #[test]
    fn it_begins_clear_and_grows_while_nothing_is_lost() {
        let (mut rate, now) = (Rate::new(), Instant::now());
        assert_eq!(rate.kbits(), BEGINS);
        // A measure is not believed at once.
        rate.measured(300);
        assert_eq!(rate.kbits(), BEGINS);
        assert_eq!(after(&mut rate, now, 0..21, 0.0), 270);
        let mut rate = Rate::new();
        assert_eq!(after(&mut rate, now, 0..21, 0.0), MOST);
    }

    #[test]
    fn a_poor_network_has_it_begin_no_longer_and_have_less() {
        let (mut rate, now) = (Rate::new(), Instant::now());
        let less = after(&mut rate, now, 0..5, 0.3);
        assert!((300..500).contains(&less), "{less}");
        assert_eq!(after(&mut rate, now, 5..60, 0.5), LEAST);
        assert!(after(&mut rate, now, 60..80, 0.0) > 400, "it comes back");
        // Late, and nothing lost.
        let mut rate = Rate::new();
        rate.heard(0.0, Some(Duration::from_secs(1)), now);
        assert!(rate.kbits() < BEGINS);
        rate.measured(5000);
        assert_eq!(rate.kbits(), MOST);
    }
}
