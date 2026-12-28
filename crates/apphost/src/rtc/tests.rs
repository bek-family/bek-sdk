//! Two apps that call one another on this computer, and one that rings.

use bek_rtc::FRAME;

use super::wit::Host;
use super::*;
use crate::calls::tests::state;
use crate::files::Shared;
use crate::private::Private;

const NEEDS: [&str; 2] = ["calls", "microphone"];

fn caller() -> AppState {
    let mut app = state(&NEEDS);
    app.recorder.offered = true;
    app
}

fn servers() -> wit::Servers {
    wit::Servers { urls: Vec::new(), username: String::new(), credential: String::new() }
}

/// What `app` says on its first line told to `other`; the states it was in.
fn tell(app: &mut AppState, other: &mut AppState, states: &mut Vec<wit::State>) {
    while let Some(event) = Host::heard(app, 0).unwrap() {
        match event {
            wit::Event::Described(sdp) => Host::answered(other, 0, sdp).unwrap().unwrap(),
            wit::Event::Candidate(way) => Host::candidate(other, 0, way).unwrap(),
            wit::Event::State(state) => {
                states.push(state);
            }
        }
    }
}

#[test]
fn two_apps_call_one_another_and_hang_up() {
    let (mut one, mut two) = (caller(), caller());
    assert_eq!(one.offer(servers()).unwrap(), Ok(0));
    Host::speaker(&mut one, 0, true).unwrap();
    let Some(wit::Event::Described(offer)) = Host::heard(&mut one, 0).unwrap() else {
        panic!("a line says first what it is");
    };
    assert_eq!(Host::answer(&mut two, offer, servers()).unwrap(), Ok(0));
    assert!(one.lines.any() && one.lines.voice().is_none(), "nothing is heard yet");
    let (began, mut states) = (Instant::now(), [Vec::new(), Vec::new()]);
    while one.lines.voice().is_none() || two.lines.voice().is_none() {
        assert!(began.elapsed() < Duration::from_secs(20), "{states:?}");
        tell(&mut two, &mut one, &mut states[1]);
        tell(&mut one, &mut two, &mut states[0]);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(one.fetches.take_arrived(), "the embedder runs the app");
    let voice = one.lines.voice().unwrap();
    assert!(voice.is_aloud() && !voice.is_muted(), "what was said before holds");
    Host::mute(&mut one, 0, true).unwrap();
    assert!(voice.is_muted());
    voice.speak_aloud(false);
    let turned = (Host::muted(&mut one, 0).unwrap(), Host::aloud(&mut one, 0).unwrap());
    assert_eq!(turned, (true, false), "the app reads what the person turned elsewhere");
    voice.hear(&[0; FRAME]);
    one.lines.hang_up();
    assert!(!voice.is_connected());
    assert_eq!([one.choice().unwrap(), one.choice().unwrap()], [Some(false), None]);
    while one.lines.any() || two.lines.any() {
        assert!(began.elapsed() < Duration::from_secs(20), "{states:?}");
        tell(&mut two, &mut one, &mut states[1]);
        tell(&mut one, &mut two, &mut states[0]);
        std::thread::sleep(Duration::from_millis(5));
    }
    let all = [wit::State::Connecting, wit::State::Connected, wit::State::Closed];
    assert_eq!(states, [&all[..], &all], "both hear the end, whoever hung up");
    assert_eq!(two.choice().unwrap(), None, "the other did not choose it");
    one.lines.hang_up();
    assert_eq!(one.choice().unwrap(), None, "there was no line to hang up");
    assert!(Host::heard(&mut two, 0).unwrap().is_none(), "it says no more");
}

#[test]
fn a_line_is_for_an_app_that_needs_it_on_a_device_that_hears() {
    for needs in [&["calls"][..], &["microphone"]] {
        let mut app = state(needs);
        app.recorder.offered = true;
        assert!(app.offer(servers()).unwrap().is_err(), "{needs:?}");
    }
    let mut deaf = state(&NEEDS);
    assert!(deaf.offer(servers()).unwrap().is_err());
    let mut app = caller();
    let lines: Vec<_> = (0..3).map(|_| app.offer(servers()).unwrap()).collect();
    assert!(lines[..2] == [Ok(0), Ok(1)] && lines[2].is_err(), "{lines:?}");
    assert!(Host::answered(&mut app, 7, String::new()).unwrap().is_err());
}

#[test]
fn it_rings_until_the_person_chooses_or_long_enough() {
    let mut app = state(&["calls"]);
    let folder = std::env::temp_dir().join(format!("bek-ring-{}", std::process::id()));
    app.shared = Shared::new(None);
    app.shared.private = Private::new(&folder);
    app.ring("Aziza".to_owned(), Some("~/faces/7.png".to_owned())).unwrap();
    let now = Instant::now();
    let ring = app.lines.ringing(now).unwrap().clone();
    assert_eq!(ring.name, "Aziza");
    assert!(ring.picture.is_some_and(|file| file.ends_with("faces/7.png")));
    assert!(app.lines.ringing(now + RINGS_FOR).is_none(), "it rings no longer");
    app.lines.choose(true);
    assert!(app.lines.ringing(now).is_none());
    assert_eq!([app.choice().unwrap(), app.choice().unwrap()], [Some(true), None]);
    app.lines.choose(false);
    assert_eq!(app.choice().unwrap(), None, "nobody called");
    app.ring("Aziza".to_owned(), None).unwrap();
    app.quiet().unwrap();
    assert!(app.lines.ringing(now).is_none() && app.choice().unwrap().is_none());
    let mut other = state(&[]);
    other.ring("Aziza".to_owned(), None).unwrap();
    assert!(other.lines.ringing(now).is_none(), "its manifest does not need it");
}
