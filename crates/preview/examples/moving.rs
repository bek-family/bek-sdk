//! How long an app takes to go on by itself, and its page to be drawn again,
//! where something on it moves: a chat with a sticker, a video. The page is
//! tapped first; then it is left alone for a few seconds, or scrolled.
//!
//! ```sh
//! cargo run --release -p bek-preview --example moving -- app.wasm data-folder [scroll] X,Y…
//! ```

use std::path::PathBuf;
use std::time::{Duration, Instant};

use bek_preview::log::Log;
use bek_preview::options::AppOptions;
use bek_preview::session::{Action, Session};

/// The screen: a phone's, 1080 by 2160 without its bars.
const SIZE: (u32, u32) = (393, 785);
const DENSITY: u16 = 275;
const LOOKED_AT: Duration = Duration::from_secs(3);

fn main() {
    let mut arguments = std::env::args().skip(1);
    let component = PathBuf::from(arguments.next().expect("the app's .wasm"));
    let mut app = AppOptions { component, ..AppOptions::default() };
    app.data = arguments.next().map(PathBuf::from);
    (app.settings.width, app.settings.height) = SIZE;
    app.settings.density = DENSITY;
    app.settings.dark = true;
    let origin = bek_preview::origin(&app).expect("the app's origin");
    let engine = apphost::engine(None).expect("an engine");
    let mut session = Session::new(engine, origin, app.settings.clone(), Log::new(false));
    let (scrolls, taps): (Vec<_>, Vec<_>) = arguments.partition(|word| word == "scroll");
    go_on(&mut session, Duration::from_secs(1), None);
    for tap in taps {
        let (x, y) = tap.split_once(',').expect("X,Y");
        let (x, y) = (x.parse().expect("a number"), y.parse().expect("a number"));
        session.act(Action::Tap { x, y });
        go_on(&mut session, Duration::from_secs(1), None);
    }
    let by = (!scrolls.is_empty()).then_some(6.0);
    let (updates, draws) = go_on(&mut session, LOOKED_AT, by);
    print([("the app", updates), ("its page", draws)]);
}

fn print(all: [(&str, Vec<f64>); 2]) {
    for (name, mut took) in all {
        took.sort_by(f64::total_cmp);
        let at = |part: usize| took.get(took.len() * part / 100).copied().unwrap_or_default();
        println!(
            "{name}: {} times, median {:.1} ms, 90% {:.1}, 99% {:.1}",
            took.len(),
            at(50),
            at(90),
            at(99)
        );
    }
}

/// The app run as it asks, for so long, scrolled `by` so much each frame:
/// how long each of its updates and each drawing took.
fn go_on(session: &mut Session, lasts: Duration, by: Option<f32>) -> (Vec<f64>, Vec<f64>) {
    session.settle();
    let (began, mut took) = (Instant::now(), (Vec::new(), Vec::new()));
    let mut frame = 0;
    while began.elapsed() < lasts {
        if let Some(by) = by {
            let dy = if frame / 40 % 2 == 0 { -by } else { by };
            session.act(Action::Scroll { x: 540.0, y: 1000.0, dx: 0.0, dy });
        }
        frame += 1;
        let before = session.timing();
        if session.tick(Instant::now()) || by.is_some() {
            session.settle();
            let after = session.timing();
            if after.updates > before.updates {
                took.0.push(after.update);
            }
            took.1.push(after.draw);
        } else {
            std::thread::sleep(session.next_wake(Instant::now()).min(Duration::from_millis(4)));
        }
    }
    took
}
