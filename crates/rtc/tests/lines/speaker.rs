//! Two who speak to one another over lines, with no devices: each says
//! something like speech at a pitch of their own, by which the other knows
//! them.

use std::f32::consts::{PI, TAU};
use std::sync::Arc;
use std::thread::sleep;
use std::time::{Duration, Instant};

use bek_rtc::{ClientConfig, Event, FRAME, Line, Net, Pictures, RATE, Servers, State};
use rustls::RootCertStore;
use rustls::pki_types::CertificateDer;

/// The network, with no authority trusted.
pub fn net() -> Net {
    trusting(None)
}

/// The network, with `certificate` alone trusted.
pub fn trusting(certificate: Option<&CertificateDer<'static>>) -> Net {
    let mut trusted = RootCertStore::empty();
    trusted.add_parsable_certificates(certificate.cloned());
    let config = ClientConfig::builder().with_root_certificates(trusted);
    let tls = Arc::new(config.with_no_client_auth());
    Net { tls, carried: Arc::default(), told: Arc::new(|| {}) }
}

/// One who speaks at `pitch`, and what they heard.
pub struct Speaker {
    pub line: Line,
    pitch: f32,
    said: usize,
    pub heard: Vec<i16>,
    pub states: Vec<State>,
    /// The ways they told of.
    pub ways: Vec<String>,
}

impl Speaker {
    pub fn new(line: Line, pitch: f32) -> Self {
        let (heard, states, ways) = (Vec::new(), Vec::new(), Vec::new());
        Self { line, pitch, said: 0, heard, states, ways }
    }

    /// 20 ms of what they say, given to the line, and of what they hear.
    pub fn speak(&mut self) {
        let voice = self.line.voice();
        let samples = self.said..self.said + FRAME;
        let said: Vec<i16> = samples.map(|at| speech(at, self.pitch)).collect();
        self.said += FRAME;
        voice.hear(&said);
        let mut heard = [0; FRAME];
        voice.play(&mut heard);
        self.heard.extend(heard);
    }

    /// What the line has to say, of which `other` is told what is for them;
    /// `lets` says which ways go through.
    fn tell(&mut self, other: &Line, lets: &impl Fn(&str) -> bool) {
        while let Some(event) = self.line.heard() {
            match event {
                Event::Described(sdp) => other.answered(&sdp).unwrap(),
                Event::Candidate(way) => {
                    if lets(&way) {
                        other.candidate(&way);
                    }
                    self.ways.push(way);
                }
                Event::State(state) => self.states.push(state),
            }
        }
    }
}

/// Something like speech: a voice's pitch, in syllables, as many in a second
/// as go with it. Two who said theirs in step would be taken for an echo.
pub fn speech(at: usize, pitch: f32) -> i16 {
    let time = at as f32 / RATE as f32;
    let syllable = (time * pitch / 60.0 * PI).sin().max(0.0);
    let tone = |nth: f32| (time * pitch * nth * TAU).sin() / nth;
    ((tone(1.0) + tone(2.0) + tone(3.0)) * syllable * 6000.0) as i16
}

/// How much of `samples` is of `pitch` (Goertzel), against the whole: 100 ms
/// at a time, as a voice may leap a little where a packet was late.
pub fn share(samples: &[i16], pitch: f32) -> f32 {
    let turn = 2.0 * (TAU * pitch / RATE as f32).cos();
    let (mut of_it, mut whole) = (0.0_f32, 1.0_f32);
    for part in samples.chunks(5 * FRAME) {
        let (mut before, mut last) = (0.0_f32, 0.0_f32);
        for sample in part {
            let sample = f32::from(*sample) / 32768.0;
            (before, last) = (last, sample + turn * last - before);
            whole += sample * sample;
        }
        let power = before * before + last * last - turn * before * last;
        of_it += 2.0 * power / part.len() as f32;
    }
    of_it / whole
}

/// A line offered with `servers`, and one that took it: the two speak for as
/// long as `until` says there is more to be heard.
pub fn call(
    (servers, net): (&Servers, &Net),
    lets: impl Fn(&str) -> bool,
    until: impl FnMut(&mut Speaker, &mut Speaker) -> bool,
) -> (Speaker, Speaker) {
    call_with([Pictures::None; 2], (servers, net), lets, until)
}

/// The same, of one who offers and one who takes the line each with those
/// `pictures`.
pub fn call_with(
    pictures: [Pictures; 2],
    (servers, net): (&Servers, &Net),
    lets: impl Fn(&str) -> bool,
    mut until: impl FnMut(&mut Speaker, &mut Speaker) -> bool,
) -> (Speaker, Speaker) {
    let asker = Line::offer(servers, pictures[0], net.clone()).unwrap();
    let Some(Event::Described(offer)) = asker.heard() else {
        panic!("a line says first what it is");
    };
    let taker = Line::answer(&offer, servers, pictures[1], net.clone()).unwrap();
    let (mut asker, mut taker) = (Speaker::new(asker, 210.0), Speaker::new(taker, 330.0));
    let began = Instant::now();
    while !until(&mut asker, &mut taker) {
        assert!(began.elapsed() < Duration::from_secs(30), "{:?} {:?}", asker.states, taker.states);
        taker.tell(&asker.line, &lets);
        asker.tell(&taker.line, &lets);
        asker.speak();
        taker.speak();
        sleep(Duration::from_millis(20));
    }
    (asker, taker)
}

/// Whether both have heard two seconds and more of the call.
pub fn both_heard(one: &mut Speaker, other: &mut Speaker) -> bool {
    let heard = |it: &Speaker| it.heard.iter().filter(|sample| **sample != 0).count();
    heard(one).min(heard(other)) > 3 * RATE as usize
}

/// The last two seconds one heard are the other's voice, and not their own.
pub fn assert_heard(speaker: &Speaker, other: f32, own: f32) {
    let last = &speaker.heard[speaker.heard.len() - 2 * RATE as usize..];
    let (theirs, back) = (share(last, other), share(last, own));
    assert!(theirs > 0.1 && theirs > back * 20.0, "{theirs} of the other, {back} of itself");
}
