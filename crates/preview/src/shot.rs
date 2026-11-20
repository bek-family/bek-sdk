//! One screen of an app, after a few steps, written to a PNG: for a test
//! that compares it with one a person has looked at, or for a terminal.
//! What the app logs goes to stderr; with `--tree`, its page's nodes go to
//! stdout.

use std::path::Path;
use std::time::{Duration, Instant};

use crate::log::Log;
use crate::options::Step;
use crate::published;
use crate::session::{Origin, Session};
use crate::settings::Settings;

/// Runs the steps and writes the screen.
///
/// # Errors
///
/// When the engine cannot be made, the PNG cannot be written, or the app
/// is not running at the end; the screen is written in that last case too.
pub fn run(
    origin: Origin,
    settings: Settings,
    out: &Path,
    steps: &[Step],
    tree: bool,
) -> Result<(), String> {
    let engine = apphost::engine(None).map_err(|error| error.to_string())?;
    let mut session = Session::new(engine, origin, settings, Log::new(true));
    session.settle();
    for step in steps {
        match step {
            Step::Act(action) => session.act(action.clone()),
            Step::Wait(time) => wait(&mut session, *time),
        }
        session.settle();
    }
    std::fs::write(out, published::png(session.screen()))
        .map_err(|error| format!("{}: {error}", out.display()))?;
    if tree {
        print!("{}", session.outline());
    }
    match session.failure() {
        Some(error) => Err(format!("the app is not running: {error}")),
        None => Ok(()),
    }
}

/// The app left to run for `time`: each frame it asks for, drawn.
fn wait(session: &mut Session, time: Duration) {
    let until = Instant::now() + time;
    while let Some(left) = until.checked_duration_since(Instant::now()) {
        std::thread::sleep(session.next_wake(Instant::now()).min(left));
        if session.tick(Instant::now()) {
            session.settle();
        }
        if left.is_zero() {
            break;
        }
    }
}
