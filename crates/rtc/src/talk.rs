//! A line's own thread: the ways to the other, what is said to them and
//! what comes from them, each as it is due. It sleeps between.

use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use mio::{Events, Poll, Token, Waker};
use str0m::bwe::Bitrate;
use str0m::change::{SdpAnswer, SdpPendingOffer};
use str0m::format::Codec;
use str0m::media::{MediaKind, Mid};
use str0m::net::{Protocol, Receive};
use str0m::rtp::{Extension, RtpPacket, RtpWrite, SeqNo};
use str0m::stats::PeerStats;
use str0m::{
    Candidate, CandidateKind, IceConnectionState, Input, Output, Rtc, RtcConfig, RtcError,
};
use turn_client_proto::types::TurnCredentials;

use crate::film::Film;
use crate::jitter::Packet;
use crate::line::{Pictures, Said};
use crate::rate::BEGINS;
use crate::servers::Server;
use crate::ways::{Found, Ways};
use crate::{Asked, Event, FRAME, Frame, Net, Quality, RATE, State, Voice};

const WAKER: Token = Token(0);
/// How long the two look for a way to one another, at first and when the
/// one they had is no more.
const SEARCH: Duration = Duration::from_secs(30);
/// How often it is measured how good the line is.
const MEASURES: Duration = Duration::from_secs(1);

/// The most sources of a voice the other is taken to have.
const MOST_SOURCES: usize = 8;

/// What a line's thread is asked.
pub enum Ask {
    /// The other took the line, on these terms.
    Answered(Box<SdpAnswer>),
    Candidate(Candidate),
    /// A server was found where it is.
    Server(Server, Vec<SocketAddr>),
    /// A packet of what is said here.
    Say(Arc<[u8]>),
    /// A frame of what is seen here, and when it was.
    Show(Frame, Instant),
    /// The codec here needs a frame of the other's that stands alone.
    Key,
    End,
}

impl From<Asked> for Ask {
    fn from(asked: Asked) -> Self {
        match asked {
            Asked::Show(frame, at) => Self::Show(frame, at),
            Asked::Key => Self::Key,
        }
    }
}

/// The way to ask it.
#[derive(Clone)]
pub struct Asks {
    asks: Sender<Ask>,
    waker: Arc<Waker>,
}

impl Asks {
    /// One, with what the thread sleeps on and hears it by.
    pub fn new() -> io::Result<(Poll, Self, Receiver<Ask>)> {
        let poll = Poll::new()?;
        let waker = Arc::new(Waker::new(poll.registry(), WAKER)?);
        let (asks, asked) = channel();
        Ok((poll, Self { asks, waker }, asked))
    }

    /// `ask` said, if the line is still there.
    pub fn tell(&self, ask: Ask) {
        if self.asks.send(ask).is_ok() {
            _ = self.waker.wake();
        }
    }
}

/// What the two have agreed on so far.
pub struct Terms {
    /// The voices' place in the descriptions.
    pub mid: Option<Mid>,
    pub pictures: Pictures,
    /// What was offered, until it is answered.
    pub pending: Option<SdpPendingOffer>,
}

/// What a line is made of here: voices alone, under keys of its own.
fn voices() -> RtcConfig {
    RtcConfig::new()
        .clear_codecs()
        .enable_opus(true, false)
        .clear_extension_map()
        .set_rtp_mode(true)
        .set_stats_interval(Some(MEASURES))
}

/// The same, and `pictures` beside them, with what the two measure the
/// network by. No packet names its media line, as an offer's are named anew
/// for others: each is known by its source, or by what it carries.
pub fn rtc(pictures: Pictures) -> Rtc {
    let mut config = voices();
    if pictures != Pictures::None {
        config = config
            .enable_vp8(true)
            .set_extension(2, Extension::AbsoluteSendTime)
            .set_extension(3, Extension::TransportSequenceNumber)
            .enable_bwe(Some(Bitrate::kbps(BEGINS.into())));
    }
    config.build(Instant::now())
}

pub struct Talk {
    rtc: Rtc,
    terms: Terms,
    poll: Poll,
    asked: Receiver<Ask>,
    ways: Ways,
    said: Arc<Said>,
    voice: Voice,
    film: Film,
    /// The other's ways, until they have said who they are.
    held: Vec<Candidate>,
    /// Those of them that are relays.
    relays: Vec<SocketAddr>,
    /// The sources of a voice the other's packets named.
    sources: Vec<u32>,
    own: Own,
    /// When the search for a way is given up; none while there is one, and
    /// until there is someone to look for.
    until: Option<Instant>,
    over: Option<State>,
}

/// Where what is said here is: the packets' numbers and moments.
struct Own {
    number: u64,
    time: u32,
    last: Option<Instant>,
}

impl Own {
    /// The next packet's. A microphone that was off is a time in which
    /// nothing was said, and not one that did not pass.
    fn next(&mut self, now: Instant) -> (SeqNo, u32) {
        let since = self.last.map(|last| now.saturating_duration_since(last));
        let paused = since.filter(|since| *since > Duration::from_millis(500));
        let samples = paused.map_or(FRAME as u128, |it| it.as_millis() * u128::from(RATE / 1000));
        self.number += 1;
        self.time = self.time.wrapping_add(samples as u32);
        self.last = Some(now);
        (self.number.into(), self.time)
    }
}

impl Talk {
    pub fn new(
        rtc: Rtc,
        terms: Terms,
        (poll, asked): (Poll, Receiver<Ask>),
        (said, voice, film): (Arc<Said>, Voice, Film),
        (net, (username, credential)): (Net, (String, String)),
    ) -> io::Result<Self> {
        let credentials = TurnCredentials::new(&username, &credential);
        let ways = Ways::new(poll.registry().try_clone()?, net, credentials, WAKER.0);
        let own = Own { number: *SeqNo::default(), time: 0, last: None };
        // One who was answered is looked for at once.
        let until = terms.pending.is_none().then(|| Instant::now() + SEARCH);
        Ok(Self {
            rtc,
            terms,
            poll,
            asked,
            ways,
            said,
            voice,
            film,
            held: Vec::new(),
            relays: Vec::new(),
            sources: Vec::new(),
            own,
            until,
            over: None,
        })
    }

    pub fn run(mut self) {
        let mut events = Events::with_capacity(64);
        while self.over.is_none() {
            let next = self.turn().unwrap_or_else(|_| {
                self.over = Some(State::Failed);
                Instant::now()
            });
            let wait = next.saturating_duration_since(Instant::now());
            if self.poll.poll(&mut events, Some(wait)).is_err() {
                continue;
            }
            for event in &events {
                self.ways.receive(event.token(), Instant::now());
            }
        }
        self.end();
    }

    /// All that is due done; when there is more to do.
    fn turn(&mut self) -> Result<Instant, RtcError> {
        while let Ok(ask) = self.asked.try_recv() {
            self.take(ask)?;
            self.go_on()?;
        }
        let ways = self.ways.go_on(Instant::now());
        while let Some(found) = self.ways.next() {
            self.find(found)?;
            self.go_on()?;
        }
        let mut next = self.go_on()?;
        while next <= Instant::now() && self.over.is_none() {
            self.rtc.handle_input(Input::Timeout(Instant::now()))?;
            next = self.go_on()?;
        }
        if let Some(due) = self.film.go_on(&mut self.rtc, Instant::now()) {
            next = self.go_on()?.min(due);
        }
        if self.until.is_some_and(|until| until <= Instant::now()) {
            self.over = Some(State::Failed);
        }
        Ok(self.until.map_or(next, |until| next.min(until)).min(ways))
    }

    fn take(&mut self, ask: Ask) -> Result<(), RtcError> {
        let now = Instant::now();
        match ask {
            Ask::Answered(answer) => {
                // A second answer changes nothing.
                if let Some(pending) = self.terms.pending.take() {
                    self.rtc.sdp_api().accept_answer(pending, *answer)?;
                    self.film.agree(&mut self.rtc, self.terms.pictures);
                    self.until = Some(now + SEARCH);
                    for candidate in std::mem::take(&mut self.held) {
                        self.rtc.add_remote_candidate(candidate);
                    }
                }
            }
            Ask::Candidate(candidate) => {
                if candidate.kind() == CandidateKind::Relayed {
                    self.relays.push(candidate.addr());
                }
                if self.terms.pending.is_some() {
                    self.held.push(candidate);
                } else {
                    self.rtc.add_remote_candidate(candidate);
                }
            }
            Ask::Server(server, addresses) => self.ways.learn(server, addresses, now),
            Ask::Say(packet) => self.say(packet, now),
            Ask::Show(frame, at) => self.film.send(&mut self.rtc, &frame, at),
            Ask::Key => self.film.lose(),
            Ask::End => self.over = Some(State::Closed),
        }
        Ok(())
    }

    fn find(&mut self, found: Found) -> Result<(), RtcError> {
        match found {
            Found::Way(way) => {
                if let Some(way) = self.rtc.add_local_candidate(way) {
                    self.said.say(Event::Candidate(way.to_sdp_string()));
                }
            }
            Found::Lost(way) => drop(self.rtc.direct_api().invalidate_candidate(&way)),
            Found::Packet { from, to, data } => {
                self.expect(&data);
                // Whatever is not the line's is let go.
                if let Ok(receive) = Receive::new(Protocol::Udp, from, to, &data) {
                    let input = Input::Receive(Instant::now(), receive);
                    if self.rtc.accepts(&input) {
                        self.rtc.handle_input(input)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// The source `packet` names, when it is one of a voice's or a
    /// picture's, taken for the other's: not all say in their description
    /// which it will be.
    fn expect(&mut self, packet: &[u8]) {
        let Some((kind, source)) = source(packet) else {
            return;
        };
        if self.film.is_again(&self.rtc, kind) {
            return;
        }
        let Some(mid) = self.film.is_of(&self.rtc, kind).or(self.terms.mid) else {
            return;
        };
        if self.sources.len() < MOST_SOURCES && !self.sources.contains(&source) {
            self.sources.push(source);
            let mut direct = self.rtc.direct_api();
            if direct.stream_rx(&source.into()).is_none() {
                direct.expect_stream_rx(source.into(), None, mid, None);
            }
        }
    }

    /// What the line has to send sent, and what it has to say heard; when it
    /// is to be woken.
    fn go_on(&mut self) -> Result<Instant, RtcError> {
        loop {
            match self.rtc.poll_output()? {
                Output::Timeout(at) => return Ok(at),
                Output::Transmit(it) => {
                    self.ways.send(it.source, it.destination, &it.contents, Instant::now());
                }
                Output::Event(event) => self.hear(event),
            }
        }
    }

    fn hear(&mut self, event: str0m::Event) {
        use str0m::Event as It;
        match event {
            It::MediaAdded(added) if added.kind == MediaKind::Audio => {
                self.terms.mid.get_or_insert(added.mid);
            }
            It::MediaAdded(added) if self.terms.pictures != Pictures::None => {
                self.film.mid.get_or_insert(added.mid);
                self.film.agree(&mut self.rtc, self.terms.pictures);
            }
            It::IceConnectionStateChange(
                IceConnectionState::Disconnected | IceConnectionState::Checking,
            ) => self.look(),
            It::IceConnectionStateChange(_) | It::Connected if self.rtc.is_connected() => {
                self.until = None;
                self.voice.connect(true);
                self.film.connect(true);
                self.be(State::Connected);
            }
            It::RtpPacket(packet) => self.came(&packet),
            It::PeerStats(stats) => self.measure(&stats),
            It::MediaEgressStats(stats) => self.film.told(&stats),
            It::EgressBitrateEstimate(kind) => self.film.measured(&kind),
            It::KeyframeRequest(asked) => self.film.wanted(asked.mid),
            It::Closed => self.over = Some(State::Closed),
            _ => {}
        }
    }

    /// There is no way to the other now: one is looked for.
    fn look(&mut self) {
        let had = matches!(self.said.state(), State::Connected | State::Disconnected);
        self.be(if had { State::Disconnected } else { State::Connecting });
        self.until.get_or_insert_with(|| Instant::now() + SEARCH);
    }

    fn be(&self, state: State) {
        if self.said.state() != state {
            self.said.say(Event::State(state));
        }
    }

    /// The number the two have for Opus.
    fn opus(&self) -> Option<str0m::media::Pt> {
        let config = self.rtc.codec_config();
        config.find(|it| it.spec().codec == Codec::Opus).map(str0m::format::PayloadParams::pt)
    }

    fn say(&mut self, packet: Arc<[u8]>, now: Instant) {
        let Some((mid, opus)) = self.terms.mid.zip(self.opus()) else {
            return;
        };
        if !self.rtc.media(mid).is_some_and(|media| media.direction().is_sending()) {
            return;
        }
        let (number, time) = self.own.next(now);
        if let Some(stream) = self.rtc.direct_api().stream_tx_by_mid(mid, None) {
            stream.write_rtp(RtpWrite::new(opus, number, time, now, packet));
        }
    }

    fn came(&mut self, packet: &RtpPacket) {
        if self.film.is_of(&self.rtc, *packet.header.payload_type).is_some() {
            self.film.came(packet, Instant::now());
        } else if Some(packet.header.payload_type) == self.opus() && !packet.payload.is_empty() {
            let (number, at) = (*packet.seq_no, packet.time.numer());
            let data = Arc::clone(&packet.payload);
            self.voice.came(*packet.header.ssrc, Packet { number, at, data }, packet.timestamp);
        }
    }

    fn measure(&self, stats: &PeerStats) {
        let pair = stats.selected_candidate_pair.as_ref();
        let took = pair.and_then(|pair| pair.current_round_trip_time).or(stats.rtt);
        let Some((pair, took)) = pair.zip(took) else {
            return;
        };
        let relayed =
            self.ways.is_relay(pair.local.addr) || self.relays.contains(&pair.remote.addr);
        let (round_trip, lost) = (took.as_millis() as u32, self.voice.lost());
        self.said.measure(Quality { round_trip, lost, relayed });
    }

    /// The other told, and the ways given back.
    fn end(&mut self) {
        self.voice.connect(false);
        self.film.connect(false);
        _ = self.rtc.close();
        _ = self.go_on();
        self.ways.end();
        self.be(self.over.unwrap_or(State::Closed));
    }
}

/// The kind of what a packet of sound or of a picture carries, and the
/// source it names (RTP, RFC 3550); none for another kind of packet.
fn source(packet: &[u8]) -> Option<(u8, u32)> {
    let kind = match packet {
        [128..=191, kind, ..] if !(192..=223).contains(kind) => kind & 0x7F,
        _ => return None,
    };
    Some((kind, u32::from_be_bytes(packet.get(8..12)?.try_into().ok()?)))
}
