//! A call with a real browser, whose lines these are made to meet: Chrome,
//! started without a window, with a profile of its own that is deleted
//! after. It opens no microphone and plays nothing. By hand, as it is not
//! everywhere:
//!
//! ```sh
//! cargo test -p bek-rtc --test lines -- --ignored
//! ```

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::{sleep, spawn};
use std::time::{Duration, Instant};

use crate::speaker::{Speaker, assert_heard, net};
use bek_rtc::{Event, Line, Pictures, RATE, Servers, State};

/// The pitch the page speaks at, and the line's.
const THEIRS: f32 = 520.0;
const OWN: f32 = 300.0;

/// The page, and what is said between it and the test.
struct Page {
    browser: Child,
    profile: PathBuf,
    said: Receiver<(String, String)>,
    tell: Arc<Mutex<VecDeque<String>>>,
}

impl Page {
    /// The page as one who offers or answers; one who `films` too.
    fn open(role: &str, films: bool) -> Self {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let films = if films { "&films" } else { "" };
        let address = format!("http://{}/?role={role}{films}", server.local_addr().unwrap());
        let (says, said) = channel();
        let tell: Arc<Mutex<VecDeque<String>>> = Arc::default();
        let to_hear = Arc::clone(&tell);
        spawn(move || {
            for stream in server.incoming().flatten() {
                let (says, to_hear) = (says.clone(), Arc::clone(&to_hear));
                spawn(move || serve(&stream, &says, &to_hear));
            }
        });
        let name = format!("bek-rtc-{role}{films}-{}", std::process::id());
        let profile = std::env::temp_dir().join(name);
        let browser = Command::new(std::env::var("CHROME").unwrap_or("google-chrome".to_owned()))
            .args(["--headless=new", "--no-first-run", "--mute-audio", "--disable-gpu"])
            .args(["--use-fake-device-for-media-stream", "--use-fake-ui-for-media-stream"])
            .arg("--autoplay-policy=no-user-gesture-required")
            .arg("--disable-features=WebRtcHideLocalIpsWithMdns")
            .arg(format!("--user-data-dir={}", profile.display()))
            .arg(address)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        Self { browser, profile, said, tell }
    }

    fn tell(&self, kind: &str, text: &str) {
        self.tell.lock().unwrap().push_back(format!("{kind}\n{text}"));
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        _ = self.browser.kill();
        _ = self.browser.wait();
        // Its other processes end a little after it.
        for _ in 0..50 {
            if std::fs::remove_dir_all(&self.profile).is_ok() || !self.profile.exists() {
                return;
            }
            sleep(Duration::from_millis(100));
        }
    }
}

/// The page's requests answered: itself, what it says and what it is told.
fn serve(stream: &TcpStream, says: &Sender<(String, String)>, tell: &Mutex<VecDeque<String>>) {
    let mut reader = BufReader::new(stream);
    loop {
        let mut head = Vec::new();
        for line in reader.by_ref().lines().map_while(Result::ok) {
            if line.is_empty() {
                break;
            }
            head.push(line.to_ascii_lowercase());
        }
        let Some(asked) = head.first() else {
            return;
        };
        let length = head.iter().find_map(|line| line.strip_prefix("content-length: "));
        let mut body = vec![0; length.map_or(0, |length| length.parse().unwrap())];
        reader.read_exact(&mut body).unwrap();
        let answer = if asked.starts_with("post /say") {
            let body = String::from_utf8(body).unwrap();
            let (kind, text) = body.split_once('\n').unwrap();
            _ = says.send((kind.to_owned(), text.to_owned()));
            String::new()
        } else if asked.starts_with("get /hear") {
            tell.lock().unwrap().pop_front().unwrap_or_default()
        } else {
            include_str!("browser.html").to_owned()
        };
        let length = answer.len();
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {length}\r\n\r\n"
        );
        if (&*stream).write_all((head + &answer).as_bytes()).is_err() {
            return;
        }
    }
}

/// What the page heard, by its pitch, and what it saw.
#[derive(Default)]
struct Got {
    heard: Vec<f32>,
    seen: Vec<String>,
}

/// The two speak until both have heard three seconds, and the page has seen
/// so many pictures; what it got. What the page shows is shown to it again.
fn speak(speaker: &mut Speaker, page: &Page, pictures: usize) -> Got {
    let (began, mut got) = (Instant::now(), Got::default());
    let loud = |it: &Speaker| it.heard.iter().filter(|it| it.unsigned_abs() > 500).count();
    let enough = |got: &Got| got.heard.len() >= 15 && got.seen.len() >= pictures;
    while loud(speaker) < 2 * RATE as usize || !enough(&got) {
        let Got { heard, seen } = &mut got;
        let states = &speaker.states;
        assert!(began.elapsed() < Duration::from_secs(30), "{states:?} {heard:?} {seen:?}");
        if let Some(picture) = speaker.line.picture() {
            if picture.takes_key() {
                picture.lose();
            }
            while let Some(frame) = picture.next(Duration::ZERO) {
                picture.send(frame, Instant::now());
            }
        }
        while let Ok((kind, text)) = page.said.try_recv() {
            match kind.as_str() {
                "description" => speaker.line.answered(&text).unwrap(),
                "candidate" => speaker.line.candidate(&text),
                "heard" => heard.push(text.parse().unwrap()),
                "seen" => seen.push(text),
                "state" => println!("the browser is {text}"),
                _ => panic!("{kind}: {text}"),
            }
        }
        while let Some(event) = speaker.line.heard() {
            match event {
                Event::Described(sdp) => page.tell("description", &sdp),
                Event::Candidate(way) => page.tell("candidate", &way),
                Event::State(state) => speaker.states.push(state),
            }
        }
        speaker.speak();
        sleep(Duration::from_millis(20));
    }
    got
}

fn assert_met(speaker: &Speaker, heard: &[f32]) {
    assert_eq!(speaker.states, [State::Connecting, State::Connected]);
    assert_heard(speaker, THEIRS, OWN);
    let own = heard.iter().filter(|pitch| (**pitch - OWN).abs() < 15.0).count();
    assert!(own * 2 > heard.len(), "the browser heard {heard:?}");
    println!("{:?}", speaker.line.quality());
}

#[test]
#[ignore = "it starts Chrome"]
fn a_browser_takes_the_line_and_the_two_hear_one_another() {
    let page = Page::open("answer", false);
    let line = Line::offer(&Servers::default(), Pictures::None, net()).unwrap();
    let mut speaker = Speaker::new(line, OWN);
    let got = speak(&mut speaker, &page, 0);
    assert_met(&speaker, &got.heard);
}

#[test]
#[ignore = "it starts Chrome"]
fn a_browsers_offer_with_a_picture_is_taken_and_the_two_hear_one_another() {
    let page = Page::open("offer", false);
    let Ok((kind, offer)) = page.said.recv_timeout(Duration::from_secs(20)) else {
        panic!("the browser says nothing");
    };
    assert!(kind == "description" && offer.contains("m=video 9 "), "{kind}: {offer}");
    let line = Line::answer(&offer, &Servers::default(), Pictures::None, net()).unwrap();
    let mut speaker = Speaker::new(line, OWN);
    let got = speak(&mut speaker, &page, 0);
    assert_met(&speaker, &got.heard);
}

/// The page saw its own picture come back: as large as it may be, its red to
/// the left and its blue to the right.
fn assert_seen(seen: &[String]) {
    let last = seen.last().expect("it saw something");
    let numbers: Vec<i32> = last.split(' ').map(|it| it.parse().unwrap()).collect();
    let [_, width, height, red, _, blue, red_too, _, blue_too] = numbers[..] else {
        panic!("{last}");
    };
    assert!(width >= 160 && width * 4 == height * 3, "{last}");
    assert!(red > blue + 80 && blue_too > red_too + 80, "{last}");
    println!("the browser saw {last}");
}

#[test]
#[ignore = "it starts Chrome"]
fn a_browser_takes_a_line_with_pictures_and_sees_what_it_shows_come_back() {
    let page = Page::open("answer", true);
    let line = Line::offer(&Servers::default(), Pictures::Both, net()).unwrap();
    let mut speaker = Speaker::new(line, OWN);
    let got = speak(&mut speaker, &page, 20);
    assert_met(&speaker, &got.heard);
    assert_seen(&got.seen);
    println!("{:?} at {} kbit/s", speaker.line.picture(), speaker.line.picture().unwrap().kbits());
}

#[test]
#[ignore = "it starts Chrome"]
fn a_browsers_offer_with_a_picture_is_taken_with_it() {
    let page = Page::open("offer", true);
    let Ok((_, offer)) = page.said.recv_timeout(Duration::from_secs(20)) else {
        panic!("the browser says nothing");
    };
    let line = Line::answer(&offer, &Servers::default(), Pictures::Both, net()).unwrap();
    let mut speaker = Speaker::new(line, OWN);
    let got = speak(&mut speaker, &page, 20);
    assert_met(&speaker, &got.heard);
    assert_seen(&got.seen);
}
