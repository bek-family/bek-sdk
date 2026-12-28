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
use bek_rtc::{Event, Line, RATE, Servers, State};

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
    fn open(role: &str) -> Self {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/?role={role}", server.local_addr().unwrap());
        let (says, said) = channel();
        let tell: Arc<Mutex<VecDeque<String>>> = Arc::default();
        let to_hear = Arc::clone(&tell);
        spawn(move || {
            for stream in server.incoming().flatten() {
                let (says, to_hear) = (says.clone(), Arc::clone(&to_hear));
                spawn(move || serve(&stream, &says, &to_hear));
            }
        });
        let name = format!("bek-rtc-{role}-{}", std::process::id());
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

/// The two speak until both have heard three seconds; what the page heard,
/// by its pitch.
fn speak(speaker: &mut Speaker, page: &Page) -> Vec<f32> {
    let (began, mut heard) = (Instant::now(), Vec::new());
    let loud = |it: &Speaker| it.heard.iter().filter(|it| it.unsigned_abs() > 500).count();
    while loud(speaker) < 2 * RATE as usize || heard.len() < 15 {
        assert!(began.elapsed() < Duration::from_secs(30), "{:?} {heard:?}", speaker.states);
        while let Ok((kind, text)) = page.said.try_recv() {
            match kind.as_str() {
                "description" => speaker.line.answered(&text).unwrap(),
                "candidate" => speaker.line.candidate(&text),
                "heard" => heard.push(text.parse().unwrap()),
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
    heard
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
    let page = Page::open("answer");
    let line = Line::offer(&Servers::default(), net()).unwrap();
    let mut speaker = Speaker::new(line, OWN);
    let heard = speak(&mut speaker, &page);
    assert_met(&speaker, &heard);
}

#[test]
#[ignore = "it starts Chrome"]
fn a_browsers_offer_with_a_picture_is_taken_and_the_two_hear_one_another() {
    let page = Page::open("offer");
    let Ok((kind, offer)) = page.said.recv_timeout(Duration::from_secs(20)) else {
        panic!("the browser says nothing");
    };
    assert!(kind == "description" && offer.contains("m=video 9 "), "{kind}: {offer}");
    let line = Line::answer(&offer, &Servers::default(), net()).unwrap();
    let mut speaker = Speaker::new(line, OWN);
    let heard = speak(&mut speaker, &page);
    assert_met(&speaker, &heard);
}
