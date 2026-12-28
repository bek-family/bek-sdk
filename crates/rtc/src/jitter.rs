//! What the other says, put back in its order and its time: packets come
//! early, late, twice or not at all, and a voice is to go on all the same.
//! They wait here as long as they have lately been late, no longer; one
//! that never came is said from the next, which carries it coarsely, or
//! guessed from those before it.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::time::Instant;

use opus_pure::{MAX_PACKET_SAMPLES, OpusDecoder};

use crate::{FRAME, RATE};

/// Samples in a millisecond.
const MS: usize = RATE as usize / 1000;
/// The least and the most a packet waits to be played, in samples.
const SOONEST: usize = 40 * MS;
const LATEST: usize = 400 * MS;
/// How many packets it is judged from how late they come: ten seconds.
const LATELY: usize = 500;
/// How many frames in a row are guessed: past them the other is silent.
const GUESSES: u32 = 5;
/// How much longer than it should be what waits is before some is left out,
/// in a quiet moment, and in any.
const LONG: usize = 40 * MS;
const TOO_LONG: usize = 200 * MS;
/// How loud a quiet moment is at most.
const QUIET: u16 = 300;

/// A packet of the voice's, as it came.
pub struct Packet {
    /// Its number, and the moment of its first sample, neither going round.
    pub number: u64,
    pub at: u64,
    pub data: Arc<[u8]>,
}

/// The other's voice.
pub struct Jitter {
    decoder: OpusDecoder,
    waiting: BTreeMap<u64, Arc<[u8]>>,
    /// The moment of the next sample to be decoded; none until it begins.
    next: Option<u64>,
    /// How many frames were guessed since a packet was played.
    guessed: u32,
    /// Decoded, and not played yet.
    ready: VecDeque<i16>,
    lateness: Lateness,
    counted: Counted,
}

impl Jitter {
    pub fn new() -> opus_pure::Result<Self> {
        Ok(Self {
            decoder: OpusDecoder::new(RATE as i32, 1)?,
            waiting: BTreeMap::new(),
            next: None,
            guessed: 0,
            ready: VecDeque::new(),
            lateness: Lateness::default(),
            counted: Counted::default(),
        })
    }

    /// `packet` came at `now`. One too late to be played is let go.
    pub fn push(&mut self, packet: Packet, now: Instant) {
        self.counted.came(packet.number);
        self.lateness.came(packet.at, now);
        if self.next.is_none_or(|next| packet.at >= next) {
            self.waiting.insert(packet.at, packet.data);
        }
    }

    /// `into` filled with what the other says now; silence when that is
    /// nothing.
    pub fn play(&mut self, into: &mut [i16]) {
        while self.ready.len() < into.len() && self.decode() {}
        for sample in into {
            *sample = self.ready.pop_front().unwrap_or(0);
        }
    }

    /// The packets lost of those sent lately, of a thousand.
    pub fn lost(&self) -> u32 {
        self.counted.lost()
    }

    /// Some more of the voice made ready; whether there is any.
    fn decode(&mut self) -> bool {
        let Some(next) = self.begun() else {
            return false;
        };
        if let Some(data) = self.waiting.remove(&next) {
            self.guessed = 0;
            return self.decoded(&data, Way::Whole);
        }
        // One sent in frames of another length than the one before it.
        self.waiting = self.waiting.split_off(&next);
        let after = self.waiting.first_key_value().map(|(at, data)| (*at, Arc::clone(data)));
        match after {
            Some((at, data)) if at <= next + FRAME as u64 => self.decoded(&data, Way::Before),
            _ if self.guessed < GUESSES => {
                self.guessed += 1;
                self.decoded(&[], Way::Whole)
            }
            // Silence, until as much waits as did at first.
            _ => {
                self.next = None;
                false
            }
        }
    }

    /// The moment the voice is at, once enough of it waits.
    fn begun(&mut self) -> Option<u64> {
        if self.next.is_none() {
            let (first, last) =
                (*self.waiting.first_key_value()?.0, *self.waiting.last_key_value()?.0);
            let waits = (last - first) as usize + FRAME;
            if waits < self.lateness.wanted() {
                return None;
            }
            (self.next, self.guessed) = (Some(first), 0);
        }
        self.next
    }

    /// `data` decoded `way`, and made ready.
    fn decoded(&mut self, data: &[u8], way: Way) -> bool {
        let mut samples = [0; MAX_PACKET_SAMPLES];
        let decoded = match way {
            Way::Whole if data.is_empty() => {
                self.decoder.decode_s16(data, FRAME, &mut samples[..FRAME])
            }
            Way::Whole => self.decoder.decode_s16(data, MAX_PACKET_SAMPLES, &mut samples),
            Way::Before => self.decoder.decode_fec_s16(data, FRAME, &mut samples[..FRAME]),
        };
        // One that cannot be read is passed over, as silence.
        let length = decoded.unwrap_or(FRAME);
        self.next = self.next.map(|next| next + length as u64);
        if !self.left_out(&samples[..length]) {
            self.ready.extend(&samples[..length]);
        }
        true
    }

    /// Whether `samples` are to be left out, as more waits than should: a
    /// quiet moment first, and any when the other is far behind.
    fn left_out(&self, samples: &[i16]) -> bool {
        let Some((next, (last, _))) = self.next.zip(self.waiting.last_key_value()) else {
            return false;
        };
        let waits = last.saturating_sub(next) as usize + FRAME;
        let over = waits.saturating_sub(self.lateness.wanted());
        let quiet = samples.iter().all(|sample| sample.unsigned_abs() < QUIET);
        over > TOO_LONG || over > LONG && quiet
    }
}

/// What is decoded of a packet: all of it, or what it says of the one before.
#[derive(Clone, Copy)]
enum Way {
    Whole,
    Before,
}

/// How late packets have lately come, each against the soonest.
#[derive(Default)]
struct Lateness {
    first: Option<(u64, Instant)>,
    /// How much later than its moment each came, in samples.
    late: VecDeque<i64>,
}

impl Lateness {
    fn came(&mut self, at: u64, now: Instant) {
        let (first, began) = *self.first.get_or_insert((at, now));
        let since = now.saturating_duration_since(began).as_micros() as i64;
        let late = since * MS as i64 / 1000 - at.cast_signed().wrapping_sub(first.cast_signed());
        if self.late.len() == LATELY {
            self.late.pop_front();
        }
        self.late.push_back(late);
    }

    /// How much is to wait for all but the latest few to be in time.
    fn wanted(&self) -> usize {
        let mut late: Vec<i64> = self.late.iter().copied().collect();
        late.sort_unstable();
        let most = late.get(late.len().saturating_sub(1 + late.len() / 50));
        let spread = most.zip(late.first()).map_or(0, |(most, least)| most - least);
        (spread as usize + FRAME).clamp(SOONEST, LATEST)
    }
}

/// The packets that came lately of those sent.
#[derive(Default)]
struct Counted {
    numbers: VecDeque<u64>,
}

impl Counted {
    fn came(&mut self, number: u64) {
        if self.numbers.len() == LATELY {
            self.numbers.pop_front();
        }
        self.numbers.push_back(number);
    }

    fn lost(&self) -> u32 {
        let ends = self.numbers.iter().min().zip(self.numbers.iter().max());
        let sent = ends.map_or(0, |(first, last)| last - first + 1);
        let lost = sent.saturating_sub(self.numbers.len() as u64);
        (lost * 1000).checked_div(sent).unwrap_or(0) as u32
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use opus_pure::{Application, MAX_PACKET_BYTES, OpusEncoder};

    use super::*;

    /// A tone in packets of 20 ms, one after another.
    fn packets(count: usize) -> Vec<Packet> {
        let mut encoder = OpusEncoder::new(RATE as i32, 1, Application::Voip).unwrap();
        (encoder.bitrate_bps, encoder.use_inband_fec) = (32_000, true);
        let tone = |at: usize| ((at as f32 * 0.05).sin() * 8000.0) as i16;
        let made = (0..count).map(|nth| {
            let frame: Vec<i16> = (nth * FRAME..(nth + 1) * FRAME).map(tone).collect();
            let mut bytes = [0; MAX_PACKET_BYTES];
            let length = encoder.encode_s16(&frame, FRAME, &mut bytes).unwrap();
            let at = 7_000 + (nth * FRAME) as u64;
            Packet { number: nth as u64, at, data: bytes[..length].into() }
        });
        made.collect()
    }

    /// How loud each 20 ms of what was played is.
    fn loudness(played: &[i16]) -> Vec<u16> {
        let frames = played.chunks(FRAME);
        frames.map(|frame| frame.iter().map(|it| it.unsigned_abs()).max().unwrap()).collect()
    }

    /// `packets` come one each 20 ms, but those `held` says are late by so
    /// many frames (or never come: none), and are played as they do.
    fn heard(packets: Vec<Packet>, held: impl Fn(u64) -> Option<usize>) -> (Jitter, Vec<i16>) {
        let mut jitter = Jitter::new().unwrap();
        let (began, count) = (Instant::now(), packets.len());
        let mut coming: Vec<(usize, Packet)> = packets
            .into_iter()
            .filter_map(|packet| Some((packet.number as usize + held(packet.number)?, packet)))
            .collect();
        let mut played = Vec::new();
        for tick in 0..count + 20 {
            let now = began + Duration::from_millis(20) * tick as u32;
            for (_, packet) in coming.extract_if(.., |(at, _)| *at <= tick) {
                jitter.push(packet, now);
            }
            let mut frame = [0; FRAME];
            jitter.play(&mut frame);
            played.extend(frame);
        }
        (jitter, played)
    }

    #[test]
    fn a_voice_is_played_as_it_came_after_a_short_wait() {
        let (jitter, played) = heard(packets(50), |_| Some(0));
        let loud = loudness(&played);
        let first = loud.iter().position(|it| *it > 5000).unwrap();
        assert!(first <= 3, "it begins at once: {first}");
        assert!(loud[first..first + 46].iter().all(|it| *it > 5000), "{loud:?}");
        assert!(loud[60..].iter().all(|it| *it < 100), "and ends: {loud:?}");
        assert_eq!(jitter.lost(), 0);
    }

    #[test]
    fn a_packet_lost_or_two_are_not_heard_as_a_gap() {
        let lost = |number| (number % 10 != 5 && number != 26).then_some(0);
        let (jitter, played) = heard(packets(50), lost);
        let loud = loudness(&played);
        assert!(loud[4..48].iter().all(|it| *it > 2500), "{loud:?}");
        assert!((100..140).contains(&jitter.lost()), "{}", jitter.lost());
    }

    #[test]
    fn packets_out_of_order_are_put_back_and_late_ones_waited_for() {
        let (_, played) = heard(packets(100), |number| Some((number % 3) as usize));
        let loud = loudness(&played);
        assert!(loud[8..95].iter().all(|it| *it > 5000), "{loud:?}");
    }

    #[test]
    fn what_came_all_at_once_does_not_stay_behind() {
        let (began, mut jitter) = (Instant::now(), Jitter::new().unwrap());
        for packet in packets(60) {
            jitter.push(packet, began);
        }
        let mut frame = [0; FRAME];
        jitter.play(&mut frame);
        let waits = jitter.waiting.len() * FRAME;
        assert!(waits <= LATEST + TOO_LONG, "{waits}");
    }

    #[test]
    fn one_sent_twice_or_long_after_its_time_is_let_go() {
        let (mut jitter, now) = (Jitter::new().unwrap(), Instant::now());
        for packet in packets(4).into_iter().chain(packets(4)) {
            jitter.push(packet, now);
        }
        assert_eq!(jitter.waiting.len(), 4);
        jitter.play(&mut [0; FRAME]);
        jitter.push(packets(1).remove(0), now);
        assert_eq!(jitter.waiting.len(), 3);
    }
}
