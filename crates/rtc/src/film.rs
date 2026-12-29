//! A line's pictures on its thread: what is sent of this one's camera, cut
//! into packets, and what comes of the other's, put together; what either
//! asks the other for; and how much the network lets.

use std::sync::Arc;
use std::time::{Duration, Instant};

use str0m::Rtc;
use str0m::bwe::{Bitrate, BweKind};
use str0m::format::{Codec, PayloadParams};
use str0m::media::{KeyframeRequestKind, Mid, Pt};
use str0m::rtp::{RtpPacket, RtpWrite, SeqNo};
use str0m::stats::MediaEgressStats;

use crate::frames::{Frames, Packet, cut};
use crate::line::Pictures;
use crate::rate::{MOST, Rate};
use crate::{Frame, Picture};

/// The least time between two frames that stand alone being asked for.
const ASKS: Duration = Duration::from_secs(1);
/// The clock of a picture's packets, in a ms.
const TICKS: u128 = 90;

pub struct Film {
    /// Its place in the descriptions; none on a line of voices alone.
    pub mid: Option<Mid>,
    picture: Picture,
    /// The last packet's number, and the moment they are counted from.
    number: u64,
    begun: Instant,
    rate: Rate,
    frames: Frames,
    /// The source of the other's packets.
    source: Option<u32>,
    /// When the other was last asked for a frame that stands alone, and
    /// whether the codec here needs one.
    asked: Option<Instant>,
    needed: bool,
}

/// What the two have agreed on of VP8.
fn agreed(rtc: &Rtc) -> Option<&PayloadParams> {
    rtc.codec_config().find(|it| it.spec().codec == Codec::Vp8)
}

/// The number they have for it.
fn vp8(rtc: &Rtc) -> Option<Pt> {
    agreed(rtc).map(PayloadParams::pt)
}

impl Film {
    pub fn new(mid: Option<Mid>, picture: Picture) -> Self {
        Self {
            mid,
            picture,
            number: *SeqNo::default(),
            begun: Instant::now(),
            rate: Rate::new(),
            frames: Frames::default(),
            source: None,
            asked: None,
            needed: false,
        }
    }

    /// The two have agreed on which of the `pictures` this one wants there
    /// are.
    pub fn agree(&self, rtc: &mut Rtc, pictures: Pictures) {
        let Some(media) = self.mid.and_then(|mid| rtc.media(mid)) else {
            return;
        };
        let there = !media.disabled();
        let ways = media.direction();
        let sends = pictures == Pictures::Both && ways.is_sending();
        self.picture.agree(there && sends, there && ways.is_receiving());
        rtc.bwe().set_bitrate(Bitrate::ZERO, Bitrate::kbps(MOST.into()));
    }

    /// The media line a packet of the kind `kind` is of, when it is a
    /// picture's.
    pub fn is_of(&self, rtc: &Rtc, kind: u8) -> Option<Mid> {
        self.mid.filter(|_| vp8(rtc).is_some_and(|vp8| *vp8 == kind))
    }

    /// Whether a packet of the kind `kind` is of a picture's sent again,
    /// which have a source of their own.
    pub fn is_again(&self, rtc: &Rtc, kind: u8) -> bool {
        self.mid.is_some()
            && agreed(rtc).and_then(PayloadParams::resend).is_some_and(|again| *again == kind)
    }

    /// `frame`, of what was seen at `at`, sent.
    pub fn send(&mut self, rtc: &mut Rtc, frame: &Frame, at: Instant) {
        let Some((mid, vp8)) = self.mid.zip(vp8(rtc)).filter(|_| self.picture.is_sent()) else {
            return;
        };
        let time = at.saturating_duration_since(self.begun).as_millis() * TICKS;
        let mut direct = rtc.direct_api();
        let Some(stream) = direct.stream_tx_by_mid(mid, None) else {
            return;
        };
        for (part, last) in cut(&frame.data) {
            self.number += 1;
            let packet = RtpWrite::new(vp8, self.number.into(), time as u32, at, part);
            stream.write_rtp(packet.marker(last).nackable(true));
        }
    }

    pub fn came(&mut self, packet: &RtpPacket, now: Instant) {
        let source = *packet.header.ssrc;
        if self.source.replace(source) != Some(source) {
            self.frames = Frames::default();
        }
        if !self.picture.is_watched() {
            return;
        }
        self.frames.push(Packet {
            number: *packet.seq_no,
            at: packet.time.numer(),
            last: packet.header.marker,
            data: Arc::clone(&packet.payload),
        });
        while let Some(frame) = self.frames.take(now) {
            self.needed &= !frame.key;
            self.picture.came(frame);
        }
    }

    /// The codec here needs a frame that stands alone.
    pub fn lose(&mut self) {
        self.frames.lose();
        self.needed = true;
    }

    /// The other asked for one, if they are who asked.
    pub fn wanted(&self, mid: Mid) {
        if self.mid == Some(mid) {
            self.picture.want_key();
        }
    }

    /// What is due done: what stays away given up, and a frame that stands
    /// alone asked for; when there is more to do.
    pub fn go_on(&mut self, rtc: &mut Rtc, now: Instant) -> Option<Instant> {
        while self.frames.due().is_some_and(|due| due <= now) && !self.frames.is_lost() {
            let Some(frame) = self.frames.take(now) else {
                break;
            };
            self.picture.came(frame);
        }
        let needs = self.picture.is_watched() && (self.needed || self.frames.is_lost());
        if !needs {
            return self.frames.due();
        }
        let source = self.source?;
        let due = self.asked.map(|asked| asked + ASKS).filter(|due| *due > now);
        if due.is_some() {
            return due;
        }
        let mut direct = rtc.direct_api();
        direct.stream_rx(&source.into())?.request_keyframe(KeyframeRequestKind::Pli);
        self.asked = Some(now);
        Some(now + ASKS)
    }

    /// What the other says of what they got.
    pub fn told(&mut self, stats: &MediaEgressStats) {
        if let Some(lost) = stats.loss.filter(|_| Some(stats.mid) == self.mid) {
            self.rate.heard(lost, stats.rtt, stats.timestamp);
            self.picture.set_kbits(self.rate.kbits());
        }
    }

    /// What the network was measured to carry, or what the other says it
    /// does.
    pub fn measured(&mut self, kind: &BweKind) {
        let (BweKind::Twcc { estimate, can_probe: true } | BweKind::Remb { estimate, .. }) = kind
        else {
            return;
        };
        self.rate.measured((estimate.as_u64() / 1000) as u32);
        self.picture.set_kbits(self.rate.kbits());
    }

    pub fn connect(&self, connected: bool) {
        self.picture.connect(connected);
    }
}
