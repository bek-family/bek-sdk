//! Pictures as packets carry them (VP8 over RTP, RFC 7741): each frame cut
//! into as many as it takes, and what the other sends put together again.
//! A frame is made of the one before it, so that they are given in their
//! order and none is passed over: where a packet stays away in spite of
//! being asked for again, all is let go until a frame that stands alone.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::Frame;

/// The most of a frame one packet has: what goes through any network, the
/// keys' and a relay's part beside it.
const PART: usize = 1100;
/// How long a packet that is missing is waited for: the time to ask for it
/// and to have it again, on a poor network.
const PATIENCE: Duration = Duration::from_millis(400);
/// The most packets that are kept.
const MOST: usize = 2048;

/// The first byte of what a packet carries: whether a frame begins there.
const BEGINS: u8 = 0x10;

/// `frame` cut into what each packet carries; and whether that is its last.
pub fn cut(frame: &[u8]) -> impl Iterator<Item = (Arc<[u8]>, bool)> {
    let last = frame.len().div_ceil(PART).saturating_sub(1);
    frame.chunks(PART).enumerate().map(move |(nth, part)| {
        let begins = if nth == 0 { BEGINS } else { 0 };
        (std::iter::once(begins).chain(part.iter().copied()).collect(), nth == last)
    })
}

/// A packet of a picture, as it came.
pub struct Packet {
    /// Its number, and its frame's moment, neither going round.
    pub number: u64,
    pub at: u64,
    /// Whether it is its frame's last.
    pub last: bool,
    pub data: Arc<[u8]>,
}

/// A packet that waits for the rest of its frame.
struct Part {
    at: u64,
    begins: bool,
    /// Whether the frame it begins stands alone.
    key: bool,
    last: bool,
    data: Arc<[u8]>,
    /// Where in it the frame's own bytes are.
    from: usize,
}

impl Part {
    /// What `packet` carries; nothing when it is not of a picture. One that
    /// carries nothing only takes a number.
    fn of(packet: Packet) -> Option<Self> {
        let Packet { at, last, data, .. } = packet;
        if data.is_empty() {
            return Some(Self { at, begins: false, key: false, last: false, data, from: 0 });
        }
        let from = described(&data)?;
        let begins = data[0] & (BEGINS | 0x07) == BEGINS;
        let key = begins && data.get(from).is_some_and(|byte| byte & 1 == 0);
        Some(Self { at, begins, key, last, data, from })
    }
}

/// How long the description of what a packet carries is, before it.
fn described(data: &[u8]) -> Option<usize> {
    let mut from = 1;
    if data[0] & 0x80 != 0 {
        let has = *data.get(1)?;
        from += 1;
        if has & 0x80 != 0 {
            from += if data.get(from)? & 0x80 == 0 { 1 } else { 2 };
        }
        from += usize::from(has & 0x40 != 0) + usize::from(has & 0x30 != 0);
    }
    (from < data.len()).then_some(from)
}

/// What the other sends, until it is whole.
#[derive(Default)]
pub struct Frames {
    waiting: BTreeMap<u64, Part>,
    /// The number the next frame begins at; none until one that stands
    /// alone came, and once some were lost.
    next: Option<u64>,
    /// Since when a packet is missing.
    missing: Option<Instant>,
    /// Whether anything came.
    any: bool,
}

impl Frames {
    pub fn push(&mut self, packet: Packet) {
        let number = packet.number;
        self.any = true;
        if self.next.is_some_and(|next| number < next) {
            return;
        }
        if let Some(part) = Part::of(packet) {
            self.waiting.insert(number, part);
        }
        while self.waiting.len() > MOST {
            self.waiting.pop_first();
        }
    }

    /// The next frame that is whole; what is missing before it given up when
    /// it stands alone, or when it stayed away for too long.
    pub fn take(&mut self, now: Instant) -> Option<Frame> {
        while self
            .next
            .is_some_and(|next| self.waiting.get(&next).is_some_and(|it| it.data.is_empty()))
        {
            self.waiting.pop_first();
            self.next = self.next.map(|next| next + 1);
        }
        let whole = self.next.and_then(|next| Some((next, self.whole(next)?)));
        let whole = whole.or_else(|| self.alone());
        if let Some((from, to)) = whole {
            self.missing = None;
            return Some(self.put_together(from, to));
        }
        if self.comes() {
            let since = *self.missing.get_or_insert(now);
            if now.saturating_duration_since(since) >= PATIENCE {
                self.give_up();
            }
        }
        None
    }

    /// The number of the last packet of the frame that begins at `from`, if
    /// all of it is there.
    fn whole(&self, from: u64) -> Option<u64> {
        let at = self.waiting.get(&from).filter(|part| part.begins)?.at;
        let mut last = from;
        loop {
            let part = self.waiting.get(&last).filter(|part| part.at == at)?;
            if part.last {
                return Some(last);
            }
            last += 1;
        }
    }

    /// The newest whole frame that stands alone.
    fn alone(&self) -> Option<(u64, u64)> {
        let mut keys = self.waiting.iter().rev().filter(|(_, part)| part.key);
        keys.find_map(|(from, _)| Some((*from, self.whole(*from)?)))
    }

    fn put_together(&mut self, from: u64, to: u64) -> Frame {
        let rest = self.waiting.split_off(&(to + 1));
        let parts = std::mem::replace(&mut self.waiting, rest);
        self.next = Some(to + 1);
        let mut frame = Frame::default();
        for part in parts.range(from..).map(|(_, part)| part) {
            frame.key |= part.key;
            frame.data.extend_from_slice(&part.data[part.from..]);
        }
        frame
    }

    /// Whether there is some of a frame that would be given once the rest of
    /// it came, and of those before it.
    fn comes(&self) -> bool {
        let waits = |part: &Part| self.next.is_some() || part.key;
        self.waiting.values().any(waits)
    }

    /// What waits let go of, but for one that stands alone and began since.
    fn give_up(&mut self) {
        if self.next.is_none() {
            self.waiting.clear();
        }
        self.lose();
    }

    /// None is given from now on until one that stands alone.
    pub fn lose(&mut self) {
        (self.next, self.missing) = (None, None);
        let key = self.waiting.iter().rev().find(|(_, part)| part.key).map(|(number, _)| *number);
        self.waiting = key.map(|key| self.waiting.split_off(&key)).unwrap_or_default();
    }

    /// Whether only a frame that stands alone helps, and none is on its way.
    pub fn is_lost(&self) -> bool {
        self.any && self.next.is_none() && !self.comes()
    }

    /// When what is missing is given up.
    pub fn due(&self) -> Option<Instant> {
        self.missing.map(|since| since + PATIENCE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame of `length` bytes, and its packets from the number `from` on.
    fn frame(key: bool, length: usize, from: u64) -> (Frame, Vec<Packet>) {
        let first = u8::from(!key);
        let data: Vec<u8> =
            std::iter::once(first).chain((1..length).map(|at| (at % 251) as u8)).collect();
        let packets = (from..)
            .zip(cut(&data))
            .map(|(number, (data, last))| Packet { number, at: from * 3000, last, data })
            .collect();
        (Frame { key, data, ..Frame::default() }, packets)
    }

    fn give(frames: &mut Frames, packets: impl IntoIterator<Item = Packet>) {
        for packet in packets {
            frames.push(packet);
        }
    }

    #[test]
    fn a_frame_is_cut_and_put_together_whatever_its_packets_order() {
        let mut frames = Frames::default();
        let now = Instant::now();
        let (first, packets) = frame(true, 5000, 10);
        assert_eq!(packets.len(), 5);
        assert!(packets.iter().all(|packet| packet.data.len() <= PART + 1));
        for packet in packets.into_iter().rev() {
            assert!(frames.take(now).is_none());
            frames.push(packet);
        }
        assert_eq!(frames.take(now), Some(first));
        let (second, packets) = frame(false, 90, 15);
        give(&mut frames, packets);
        assert_eq!(frames.take(now), Some(second));
        assert!(frames.take(now).is_none() && !frames.is_lost());
    }

    #[test]
    fn a_packet_that_comes_late_is_waited_for_and_one_that_does_not_is_given_up() {
        let mut frames = Frames::default();
        let now = Instant::now();
        give(&mut frames, frame(true, 2000, 0).1);
        assert!(frames.take(now).is_some());
        let (second, mut late) = frame(false, 2000, 2);
        let (third, packets) = frame(false, 300, 4);
        let missing = late.remove(1);
        give(&mut frames, late.into_iter().chain(packets));
        assert!(frames.take(now).is_none() && frames.due() == Some(now + PATIENCE));
        frames.push(missing);
        let soon = now + PATIENCE / 2;
        assert_eq!([frames.take(soon), frames.take(soon)], [Some(second), Some(third)]);
        // Another, that never comes.
        give(&mut frames, frame(false, 300, 6).1);
        assert!(frames.take(soon).is_none() && !frames.is_lost());
        assert!(frames.take(soon + PATIENCE).is_none() && frames.is_lost());
        give(&mut frames, frame(false, 300, 7).1);
        assert!(frames.take(soon + PATIENCE).is_none(), "it stands on what was lost");
        let (key, packets) = frame(true, 3000, 8);
        give(&mut frames, packets);
        assert_eq!(frames.take(soon + PATIENCE), Some(key));
    }

    #[test]
    fn a_first_frame_whose_packets_come_is_not_asked_for_until_it_is_late() {
        let (mut frames, now) = (Frames::default(), Instant::now());
        let (_, mut packets) = frame(true, 3000, 0);
        packets.remove(1);
        give(&mut frames, packets);
        assert!(frames.take(now).is_none() && !frames.is_lost(), "the rest is on its way");
        assert!(frames.take(now + PATIENCE).is_none() && frames.is_lost());
    }

    #[test]
    fn what_stands_alone_is_not_kept_waiting_and_packets_of_nothing_only_count() {
        let mut frames = Frames::default();
        let now = Instant::now();
        give(&mut frames, frame(false, 50, 1).1);
        assert!(frames.take(now).is_none() && frames.is_lost(), "a picture is not begun midway");
        let (key, packets) = frame(true, 50, 4);
        give(&mut frames, packets);
        assert_eq!(frames.take(now), Some(key));
        frames.push(Packet { number: 5, at: 12_000, last: false, data: Arc::new([]) });
        let (next, packets) = frame(false, 50, 6);
        give(&mut frames, packets);
        assert_eq!(frames.take(now), Some(next));
    }

    #[test]
    fn what_other_makers_say_of_their_packets_is_read() {
        // A picture's number in one byte and in two, and its layers.
        for (begins, length) in [
            (&[0x90, 0x80, 0x11][..], 3),
            (&[0x90, 0x80, 0x81, 0x11], 4),
            (&[0x90, 0xE0, 0x81, 0x11, 7, 0x20], 6),
            (&[0x10], 1),
        ] {
            let data = [begins, &[0, 1, 2]].concat();
            assert_eq!(described(&data), Some(length));
            let packet = Packet { number: 1, at: 1, last: true, data: data.into() };
            let mut frames = Frames::default();
            frames.push(packet);
            let frame = frames.take(Instant::now());
            assert_eq!(frame, Some(Frame { key: true, data: vec![0, 1, 2], ..Frame::default() }));
        }
        assert_eq!(described(&[0x90, 0x80]), None);
    }
}
