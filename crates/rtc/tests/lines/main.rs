//! Two lines to one another, on this computer alone.

mod browser;
mod pictures;
mod relay;
mod speaker;

use std::sync::atomic::Ordering;
use std::thread::sleep;
use std::time::{Duration, Instant};

use bek_rtc::{Event, Line, Net, Pictures, RATE, Servers, State};
use relay::Relay;
use speaker::{Speaker, assert_heard, both_heard, call, net, trusting};

#[test]
fn two_lines_find_one_another_and_carry_both_voices() {
    let net = net();
    let (asker, taker) = call((&Servers::default(), &net), |_| true, both_heard);
    for speaker in [&asker, &taker] {
        assert_eq!(speaker.states, [State::Connecting, State::Connected]);
        let quality = speaker.line.quality().unwrap();
        assert!(quality.round_trip < 200 && quality.lost < 50 && !quality.relayed, "{quality:?}");
    }
    assert_heard(&asker, 330.0, 210.0);
    assert_heard(&taker, 210.0, 330.0);
    assert!(net.carried.load(Ordering::Relaxed) > 20_000, "what it carries is counted");
}

/// A call that goes through a relay at `url` alone.
fn relayed(url: String, net: &Net) {
    let (username, credential) = ("ali".to_owned(), "sir".to_owned());
    let servers = Servers { urls: vec![url], username, credential };
    let relay = |way: &str| way.contains("typ relay");
    let (asker, taker) = call((&servers, net), relay, both_heard);
    assert!(asker.ways.iter().any(|way| relay(way)), "{:?}", asker.ways);
    assert_heard(&asker, 330.0, 210.0);
    assert_heard(&taker, 210.0, 330.0);
    assert!(asker.line.quality().unwrap().relayed);
}

#[test]
fn a_call_goes_through_a_relay_over_datagrams() {
    let relay = Relay::over_datagrams();
    relayed(format!("turn:127.0.0.1:{}?transport=udp", relay.port), &net());
}

#[test]
fn a_call_goes_through_a_relay_over_a_stream() {
    let relay = Relay::over_streams(false);
    relayed(format!("turn:127.0.0.1:{}?transport=tcp", relay.port), &net());
}

#[test]
fn a_call_goes_through_a_relay_under_tls() {
    let relay = Relay::over_streams(true);
    let net = trusting(relay.certificate.as_ref());
    relayed(format!("turns:localhost:{}", relay.port), &net);
}

/// The events of `line` for as long as `enough` does not say they are all.
fn events(line: &Line, enough: impl Fn(&Event) -> bool) -> Vec<Event> {
    let (began, mut events) = (Instant::now(), Vec::new());
    while began.elapsed() < Duration::from_secs(10) {
        while let Some(event) = line.heard() {
            let last = enough(&event);
            events.push(event);
            if last {
                return events;
            }
        }
        sleep(Duration::from_millis(5));
    }
    panic!("it never came: {events:?}");
}

#[test]
fn an_offer_is_of_a_voice_alone_and_its_ways_come_after_it() {
    let line = Line::offer(&Servers::default(), Pictures::None, net()).unwrap();
    let events = events(&line, |event| matches!(event, Event::Candidate(_)));
    let [Event::Described(sdp), Event::Candidate(way)] = &events[..] else {
        panic!("{events:?}");
    };
    for has in ["\r\na=mid:0\r\n", "\r\na=group:BUNDLE 0\r\n", "a=rtcp-mux", "opus/48000/2"] {
        assert!(sdp.contains(has), "{has} in {sdp}");
    }
    assert_eq!(sdp.matches("\r\nm=").count(), 1, "{sdp}");
    assert!(!sdp.contains("a=candidate") && !sdp.contains("end-of-candidates"), "{sdp}");
    assert!(way.starts_with("candidate:") && way.contains(" udp ") && way.contains("typ host"));
    assert!(line.answered("nothing of the kind").is_err());
}

#[test]
fn an_offer_with_a_picture_is_taken_without_it() {
    let line =
        Line::answer(include_str!("offer-video.sdp"), &Servers::default(), Pictures::None, net())
            .unwrap();
    let Some(Event::Described(sdp)) = line.heard() else {
        panic!("a line says first what it is");
    };
    let lines: Vec<&str> = sdp.lines().filter(|line| line.starts_with("m=")).collect();
    assert_eq!(lines.len(), 2, "{sdp}");
    assert!(lines[0].starts_with("m=audio 9 ") && lines[1].starts_with("m=video 0 "), "{sdp}");
    assert!(sdp.contains("a=group:BUNDLE 0\r\n"), "{sdp}");
    assert!(Line::answer("v=0", &Servers::default(), Pictures::None, net()).is_err());
}

#[test]
fn one_who_is_muted_is_not_heard_and_one_who_hangs_up_is_gone() {
    let mut muted_at = None;
    let muted = |asker: &mut Speaker, taker: &mut Speaker| {
        if muted_at.is_none() && both_heard(asker, taker) {
            asker.line.voice().mute(true);
            muted_at = Some(taker.heard.len());
        }
        muted_at.is_some_and(|at| taker.heard.len() > at + 2 * RATE as usize)
    };
    let (asker, taker) = call((&Servers::default(), &net()), |_| true, muted);
    let last = &taker.heard[taker.heard.len() - RATE as usize..];
    assert!(last.iter().all(|sample| sample.unsigned_abs() < 200), "they hear nothing");
    drop(asker);
    let gone = |event: &Event| matches!(event, Event::State(State::Closed));
    events(&taker.line, gone);
}
