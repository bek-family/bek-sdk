//! `bek-preview`: an app on the computer as the phone shows it. Its page is
//! drawn by the phone's own crates (`bek-page`, `bek-render`), so that what
//! the preview shows is what the phone shows, pixel for pixel.
//!
//! Served, the app runs live on a page at `http://127.0.0.1:7300`: taps,
//! scrolling, typing and Back; its elements with their boxes and styles,
//! its log and its store; the theme, the language and the page's size
//! changed; and the app started again whenever its component is built
//! again. The same API serves programs: an editor, a test, an agent.
//! `shot` draws one screen after a few steps, for a test or a terminal.

mod http;
mod inspect;
mod log;
mod options;
mod published;
mod server;
mod session;
mod settings;
mod shot;
mod watch;

use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Instant;

use apphost::Manifest;

use crate::log::Log;
use crate::options::{AppOptions, Command};
use crate::published::Shared;
use crate::server::Server;
use crate::session::{Identity, Origin, Session};

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let result = options::parse(&arguments).and_then(|command| match command {
        Command::Serve { app, port } => serve(app, port),
        Command::Shot { app, out, steps, tree } => {
            shot::run(origin(&app), app.settings, &out, &steps, tree)
        }
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("bek-preview: {error}");
            ExitCode::FAILURE
        }
    }
}

/// The app live: the server on threads of its own, the session on this
/// one, until the process is ended.
fn serve(app: AppOptions, port: u16) -> Result<(), String> {
    let listener = TcpListener::bind(("127.0.0.1", port))
        .map_err(|error| format!("port {port}: {error} (another with --port)"))?;
    let engine = apphost::engine(None).map_err(|error| error.to_string())?;
    let mut session = Session::new(engine, origin(&app), app.settings, Log::new(true));
    session.settle();
    let shared = Arc::new(Shared::default());
    shared.publish(&mut session);
    let (orders, received) = mpsc::channel();
    let server = Server { shared: Arc::clone(&shared), orders, port };
    std::thread::Builder::new()
        .name("server".to_owned())
        .spawn(move || server.serve(&listener))
        .map_err(|error| error.to_string())?;
    println!("bek-preview: http://127.0.0.1:{port}");
    loop {
        match received.recv_timeout(session.next_wake(Instant::now())) {
            Ok(order) => {
                session.act(order.action);
                session.settle();
                let _ = order.done.send(shared.publish(&mut session));
            }
            Err(RecvTimeoutError::Timeout) => {
                if session.tick(Instant::now()) {
                    session.settle();
                    shared.publish(&mut session);
                }
            }
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
    }
}

/// The app's name and title, from its manifest when it has one, and where
/// its store is kept.
fn origin(app: &AppOptions) -> Origin {
    let manifest = manifest_of(app);
    let name = manifest.as_ref().map_or_else(|| file_name(&app.component), |m| m.name.clone());
    let language = app.settings.locale.split('-').next().unwrap_or_default();
    let title = manifest.as_ref().map_or_else(|| name.clone(), |m| m.title(language).to_owned());
    let data =
        app.data.clone().unwrap_or_else(|| std::env::temp_dir().join("bek-preview").join(&name));
    // Absolute, so that the log and an editor name it the same wherever
    // the preview was started.
    let component = std::fs::canonicalize(&app.component).unwrap_or_else(|_| app.component.clone());
    let identity = Identity { name, title, component };
    // An app with no manifest says nothing of what it needs: the preview
    // lets it do everything, as one cannot be told from the other.
    let origins = manifest.as_ref().map_or_else(Vec::new, |m| m.network.clone());
    let needs = manifest.map_or_else(|| ALL_NEEDS.map(str::to_owned).to_vec(), |m| m.needs);
    Origin { identity, data, needs, origins }
}

/// Everything an app may need (the phone's world's interfaces say which),
/// for one with no manifest.
const ALL_NEEDS: [&str; 10] = [
    "storage",
    "notify",
    "background",
    "telephony",
    "messaging",
    "location",
    "contacts",
    "alarm",
    "files",
    "camera",
];

/// The app's manifest: the one given, or its package's own (bek-host's
/// ADR-1), or `<name>.manifest` beside its component; none without a name.
fn manifest_of(app: &AppOptions) -> Option<Manifest> {
    let given = app.manifest.as_ref().and_then(|path| std::fs::read_to_string(path).ok());
    let packed = || {
        let component = std::fs::read(&app.component).ok()?;
        Manifest::of_component(&component).ok()
    };
    let written = || std::fs::read_to_string(beside(&app.component)?).ok();
    let manifest = match given {
        Some(text) => Some(Manifest::parse(&text)),
        None => packed().or_else(|| written().map(|text| Manifest::parse(&text))),
    };
    manifest.filter(|manifest| !manifest.name.is_empty())
}

/// `<name>.manifest` beside `<name>.component.wasm` or `<name>.wasm`.
fn beside(component: &Path) -> Option<PathBuf> {
    let path = component.with_file_name(format!("{}.manifest", file_name(component)));
    path.exists().then_some(path)
}

/// The app's name by its file: `counter` for `counter.component.wasm`.
fn file_name(component: &Path) -> String {
    let file = component.file_name().and_then(|name| name.to_str()).unwrap_or("app");
    let name = file.strip_suffix(".wasm").unwrap_or(file);
    name.strip_suffix(".component").unwrap_or(name).to_owned()
}
