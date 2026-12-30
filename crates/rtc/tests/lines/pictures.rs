//! Two lines with pictures: frames that are none of a codec's, as a line
//! reads no more of one than whether it stands alone.

use std::time::{Duration, Instant};

use bek_rtc::{Event, Frame, Line, Picture, Pictures, Servers};

use crate::relay::Relay;
use crate::speaker::{Speaker, call_with, net};

/// A frame of `length` bytes that says which it is.
fn frame(key: bool, nth: u8, length: usize) -> Frame {
    let mut data = vec![nth; length];
    data[0] = u8::from(!key);
    Frame { key, data, ..Frame::default() }
}

/// The frames of `picture` that came.
fn came(picture: &Picture) -> Vec<Frame> {
    std::iter::from_fn(|| picture.next(Duration::ZERO)).collect()
}

/// The pictures of both, which are of a line that has them.
fn pictures(asker: &Speaker, taker: &Speaker) -> [Picture; 2] {
    [asker, taker].map(|speaker| speaker.line.picture().expect("it has pictures"))
}

#[test]
fn two_lines_carry_both_pictures_whole_and_in_their_order() {
    let mut sent = 0;
    let mut got = [Vec::new(), Vec::new()];
    let until = |asker: &mut Speaker, taker: &mut Speaker| {
        let both = pictures(asker, taker);
        if both.iter().all(Picture::is_sent) && sent < 40 {
            for (picture, length) in both.iter().zip([9000, 700]) {
                let key = sent == 0;
                picture.send(frame(key, sent, if key { 60_000 } else { length }), Instant::now());
            }
            sent += 1;
        }
        for (got, picture) in got.iter_mut().zip(&both) {
            got.extend(came(picture));
        }
        got.iter().all(|got| got.len() == 40)
    };
    call_with([Pictures::Both; 2], (&Servers::default(), &net()), |_| true, until);
    for (got, length) in got.iter().zip([700, 9000]) {
        assert_eq!(got[0], frame(true, 0, 60_000));
        let rest = (1..40).map(|nth| frame(false, nth, length));
        assert!(got[1..].iter().cloned().eq(rest), "each is what was sent");
    }
}

#[test]
fn one_who_cannot_go_on_or_looks_again_asks_for_a_frame_that_stands_alone() {
    let (mut step, mut keys, mut nth) = (0, 0, 0);
    let mut heard = Vec::new();
    let until = |asker: &mut Speaker, taker: &mut Speaker| {
        let [films, watches] = pictures(asker, taker);
        if !films.is_sent() {
            return false;
        }
        let key = films.takes_key() || nth == 0;
        keys += u8::from(key);
        films.send(frame(key, nth, 400), Instant::now());
        nth = nth.wrapping_add(1);
        let got = came(&watches);
        if got.iter().any(|frame| frame.key) {
            step += 1;
            heard.push(step);
            match step {
                1 => watches.lose(),
                2 => watches.watch(false),
                _ => return true,
            }
        } else if step == 2 {
            assert!(got.is_empty(), "nothing is kept of what is not looked at");
            watches.watch(true);
        }
        false
    };
    call_with([Pictures::Both; 2], (&Servers::default(), &net()), |_| true, until);
    assert_eq!(heard, [1, 2, 3]);
    assert!(keys <= 4, "{keys} were asked for, a second apart");
}

#[test]
fn what_a_poor_network_loses_of_a_picture_is_sent_again() {
    let relay = Relay::that_loses(Some(12));
    let url = format!("turn:127.0.0.1:{}?transport=udp", relay.port);
    let (username, credential) = ("ali".to_owned(), "sir".to_owned());
    let servers = Servers { urls: vec![url], username, credential };
    let (mut sent, mut got) = (0, Vec::new());
    let until = |asker: &mut Speaker, taker: &mut Speaker| {
        let [films, watches] = pictures(asker, taker);
        // They go on, as a camera's do, until the hundredth came: that one is
        // lost is known by those after it.
        if films.is_sent() && sent < 200 {
            let key = films.takes_key() || sent == 0;
            films.send(frame(key, sent, if key { 9000 } else { 3000 }), Instant::now());
            sent += 1;
        }
        got.extend(came(&watches).into_iter().map(|frame| frame.data[1]));
        got.last() >= Some(&99)
    };
    let through = |way: &str| way.contains("typ relay");
    call_with([Pictures::Both; 2], (&servers, &net()), through, until);
    got.retain(|picture| *picture < 100);
    assert!(got.is_sorted() && got.len() > 95, "{} of 100 came: {got:?}", got.len());
}

/// What the two agreed on: whether each sends, and takes.
fn agreed(which: [Pictures; 2]) -> [(bool, bool); 2] {
    let mut agreed = None;
    let until = |asker: &mut Speaker, taker: &mut Speaker| {
        let both = [asker, taker].map(|speaker| speaker.line.picture());
        let ways = both.map(|picture| {
            picture.map_or((false, false), |picture| (picture.is_sent(), picture.is_taken()))
        });
        let connected = ways.iter().any(|(sent, taken)| *sent || *taken);
        agreed = Some(ways);
        connected && ways[0] == (ways[1].1, ways[1].0) || which.contains(&Pictures::None)
    };
    call_with(which, (&Servers::default(), &net()), |_| true, until);
    agreed.unwrap()
}

#[test]
fn one_with_no_camera_sees_the_other_and_is_not_seen() {
    let (both, takes, sends) = ((true, true), (false, true), (true, false));
    assert_eq!(agreed([Pictures::Both, Pictures::Both]), [both, both]);
    assert_eq!(agreed([Pictures::Both, Pictures::Theirs]), [sends, takes]);
    assert_eq!(agreed([Pictures::Theirs, Pictures::Both]), [takes, sends]);
}

#[test]
fn an_offer_with_a_picture_is_as_everyone_elses() {
    let line = Line::offer(&Servers::default(), Pictures::Both, net()).unwrap();
    let Some(Event::Described(sdp)) = line.heard() else {
        panic!("a line says first what it is");
    };
    let media: Vec<&str> = sdp.lines().filter(|line| line.starts_with("m=")).collect();
    assert!(media[0].starts_with("m=audio 9 ") && media[1].starts_with("m=video 9 "), "{sdp}");
    for has in ["a=group:BUNDLE 0 1\r\n", "a=mid:0\r\n", "a=mid:1\r\n", "VP8/90000", "nack pli"] {
        assert!(sdp.contains(has), "{has} in {sdp}");
    }
    assert!(!sdp.contains("video-orientation"), "pictures are upright as they are");
    assert_eq!(sdp.matches("a=sendrecv").count(), 2, "{sdp}");
    let refused = Line::answer(&sdp, &Servers::default(), Pictures::None, net()).unwrap();
    assert!(refused.picture().is_none());
    let taken = Line::answer(&sdp, &Servers::default(), Pictures::Theirs, net()).unwrap();
    let Some(Event::Described(answer)) = taken.heard() else {
        panic!("a line says first what it is");
    };
    assert!(answer.contains("m=video 9 ") && answer.contains("a=recvonly"), "{answer}");
}

#[test]
fn a_picture_the_other_refuses_is_neither_sent_nor_taken() {
    let mut turns = 0;
    let until = |asker: &mut Speaker, taker: &mut Speaker| {
        let refused = asker.line.picture().unwrap();
        assert!(!refused.is_sent() && !refused.is_taken());
        turns += u8::from(crate::speaker::both_heard(asker, taker));
        turns > 5
    };
    let which = [Pictures::Both, Pictures::None];
    call_with(which, (&Servers::default(), &net()), |_| true, until);
}
