//! How long an app's page takes to draw as it is scrolled, a frame after
//! another, on a canvas as large as a phone's screen:
//!
//! ```sh
//! cargo run --release -p bek-preview --example frames -- app.wasm store-folder
//! ```

use std::path::PathBuf;
use std::time::{Duration, Instant};

use bek_preview::log::Log;
use bek_preview::options::AppOptions;
use bek_preview::session::{Action, Session};

/// The screen: a phone's, 1220 by 2712 at 520 dots an inch.
const SIZE: (u32, u32) = (375, 834);
const DENSITY: u16 = 325;
const FRAMES: u32 = 120;

fn main() {
    let mut arguments = std::env::args().skip(1);
    let component = PathBuf::from(arguments.next().expect("the app's .wasm"));
    let mut app = AppOptions { component, ..AppOptions::default() };
    app.store = arguments.next().map(PathBuf::from);
    (app.settings.width, app.settings.height) = SIZE;
    app.settings.density = DENSITY;
    let origin = bek_preview::origin(&app).expect("the app's origin");
    let engine = apphost::engine(None).expect("an engine");
    let mut session = Session::new(engine, origin, app.settings.clone(), Log::new(false));
    for _ in 0..20 {
        session.settle();
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut took = Vec::new();
    for frame in 0..FRAMES {
        let dy = if frame < FRAMES / 2 { 26.0 } else { -26.0 };
        session.act(Action::Scroll { x: 600.0, y: 1600.0, dx: 0.0, dy });
        let began = Instant::now();
        session.settle();
        took.push(began.elapsed());
    }
    took.sort();
    let at = |part: usize| took[took.len() * part / 100].as_secs_f64() * 1000.0;
    println!("a frame: median {:.1} ms, 90% {:.1} ms, slowest {:.1} ms", at(50), at(90), at(99));
}
