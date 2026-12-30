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
//! A library too, for `bek-app`, which previews an app it built.

pub mod calling;
mod camera;
pub mod check;
mod filming;
mod films;
mod http;
pub mod inspect;
pub mod log;
mod media;
pub mod options;
pub mod phone;
mod published;
mod recorder;
mod server;
pub mod session;
pub mod settings;
mod sharing;
mod shot;
pub mod store;
pub mod system;
mod watch;

use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Instant;

use apphost::Manifest;

use crate::camera::{Camera, PhoneCameras};
use crate::log::Log;
use crate::options::{AppOptions, Command};
use crate::published::Shared;
use crate::server::Server;
use crate::session::{Identity, Origin, Session};
use crate::store::Store;

/// Does what `arguments` (the command line, the program's name left out)
/// ask: the app served, or one screen shot.
///
/// # Errors
///
/// When they are not what `options::USAGE` says, or the app cannot be
/// shown.
pub fn run(arguments: &[String]) -> Result<(), String> {
    match options::parse(arguments)? {
        Command::Serve { app, port } => serve(app, port),
        Command::Shot { app, out, steps, tree } => {
            shot::run(origin(&app)?, app.settings, &out, &steps, tree)
        }
    }
}

/// The app live: the server on threads of its own, the session on this
/// one, until the process is ended.
fn serve(app: AppOptions, port: u16) -> Result<(), String> {
    let listener = TcpListener::bind(("127.0.0.1", port))
        .map_err(|error| format!("port {port}: {error} (another with --port)"))?;
    let engine = apphost::engine(None).map_err(|error| error.to_string())?;
    let mut session = Session::new(engine, origin(&app)?, app.settings, Log::new(true));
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
///
/// # Errors
///
/// When its manifest cannot be read.
pub fn origin(app: &AppOptions) -> Result<Origin, String> {
    let manifest = manifest_of(app)?.unwrap_or_else(|| of_anything(&file_name(&app.component)));
    let name = manifest.name.clone();
    let language = app.settings.locale.split('-').next().unwrap_or_default();
    let title = manifest.title(language).to_owned();
    let data =
        app.data.clone().unwrap_or_else(|| std::env::temp_dir().join("bek-preview").join(&name));
    // Absolute, so that the log and an editor name it the same wherever
    // the preview was started.
    let component = fs::canonicalize(&app.component).unwrap_or_else(|_| app.component.clone());
    let identity = Identity { name, title, component };
    let written = written_manifest(app).and_then(|path| fs::canonicalize(path).ok());
    let folder = written.and_then(|path| path.parent().map(Path::to_owned));
    let phone = phone::read(app.phone.as_deref(), app.place)?;
    let (files, fonts) = (app.files.clone(), app.fonts.clone());
    let store = app.store.as_deref().map(|store| Store::open(store, language, &app.installed));
    let store = store.transpose()?;
    let system = system::phone(app.settings.system(), &app.system, store.as_ref())?;
    let opened_with = app.opened_with.clone();
    let shared_with = sharing::named(&app.shared_with, Path::new(""));
    let camera =
        app.camera.as_deref().map(|file| Camera::of(file, PhoneCameras::all())).transpose()?;
    let offers = app.offers;
    let canned = None;
    Ok(Origin {
        identity,
        data,
        manifest,
        canned,
        folder,
        fonts,
        phone,
        files,
        store,
        system,
        opened_with,
        shared_with,
        camera,
        offers,
    })
}

/// The manifest of an app `name` that has none, and so says nothing of what
/// it needs: the preview lets it do everything, as one cannot be told from
/// the other.
fn of_anything(name: &str) -> Manifest {
    let mut any = Manifest::named(name, "");
    any.needs = ALL_NEEDS.map(str::to_owned).to_vec();
    any.takes = Manifest::SHARED.map(str::to_owned).to_vec();
    any
}

/// Everything an app may need (the phone's world's interfaces say which),
/// for one with no manifest.
const ALL_NEEDS: [&str; 15] = [
    "store",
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
    "microphone",
    "calls",
    "web",
    "links",
];

/// The app's manifest: the `manifest.toml` given, or its package's own
/// (bek-host's ADR-1), or the `manifest.toml` of the folder it was built in,
/// the nearest above its component; none when it has none.
fn manifest_of(app: &AppOptions) -> Result<Option<Manifest>, String> {
    if app.manifest.is_none() {
        let packed = fs::read(&app.component).ok().and_then(|component| {
            Manifest::of_component(&component).ok().filter(|manifest| !manifest.name.is_empty())
        });
        if packed.is_some() {
            return Ok(packed);
        }
    }
    let Some(path) = written_manifest(app) else {
        return Ok(None);
    };
    let text = fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    Manifest::parse(&text).map(Some).map_err(|error| format!("{}: {error}", path.display()))
}

/// The app's `manifest.toml`: the one given, else the nearest above its
/// component, in the folder the app is written in.
fn written_manifest(app: &AppOptions) -> Option<PathBuf> {
    let above = || {
        let folders = app.component.ancestors().skip(1);
        folders.map(|folder| folder.join(Manifest::FILE)).find(|path| path.exists())
    };
    app.manifest.clone().or_else(above)
}

/// The app's name by its file: `counter` for `counter.component.wasm`.
fn file_name(component: &Path) -> String {
    let file = component.file_name().and_then(|name| name.to_str()).unwrap_or("app");
    let name = file.strip_suffix(".wasm").unwrap_or(file);
    name.strip_suffix(".component").unwrap_or(name).to_owned()
}
