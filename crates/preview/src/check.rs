//! An app's headless tests: each `tests/<name>.toml` of its folder, steps
//! a person would take and what the page must then show, run as the
//! preview runs the app, its time standing still at the phone's test
//! moment. A step is a table of one key:
//!
//! ```toml
//! about = "A tap on Add one counts it"
//! locale = "uz-UZ"   # the phone's language (en-US)
//! dark = true        # the dark theme (light)
//! files = "tests/files"       # the phone's shared files, copied (none)
//! phone = "tests/phone.json"  # its contacts, calls and messages (none)
//! camera = "tests/view.png"   # what its camera sees (it has none)
//! offers = true               # its pickers and wallpaper are there (not)
//! opened_with = "+998901234567"  # as another app opens it (launch)
//! shared_with = ["Look", "tests/files/a.jpg"]  # as another app shares words
//!                    # and files of the app's folder with it (share)
//! store = "tests/store"       # the repository a Store app is shown (none)
//! installed = ["notes=0.1.0"] # the apps installed from it
//! size = "1120x780"           # the page's size (the phone's)
//!
//! [network]          # what the network answers, the real one never reached:
//!                    # how an address begins, and the file it is given
//! "https://api.example.com/v1/forecast?" = "tests/net/forecast.json"
//!
//! [cameras]          # what its cameras have, when that is not all there is,
//!                    # of these; and what they say (what is left out here,
//!                    # they have not, or do not say)
//! has = ["front", "wide", "light", "steady", "all-pixels", "four-k", "place"]
//! photo = [3472, 4624]   # a photo's pixels, whole (else the picture's)
//! video = [1080, 1920]   # a video's
//! rate = 30              # and its frames a second
//!
//! [times]            # when its shared files were last changed (the test
//!                    # moment), in Tashkent's time, as the phone's is
//! "Documents/list.txt" = "2026-11-09 08:13"
//!
//! [[step]]
//! tap = "Add one"    # what shows these words, a field with this placeholder, or
//!                    # what a screen reader names so (aria-label)
//! [[step]]
//! swipe_left = "Milk"   # a finger moved from these words half the screen left
//! [[step]]
//! swipe_right = "Milk"  # or right, and lifted
//! [[step]]
//! hold = "Milk"      # a finger held on these words, and lifted; on a field's
//!                    # text, the word there is selected
//! [[step]]
//! drag = ["Milk", 30, -80]  # moved from them, right and down (and again,
//!                    # by each two more), and lifted
//! [[step]]
//! press = "Milk"     # a finger put down on these words and kept there through
//!                    # the steps after it
//! [[step]]
//! move = [30, -80]   # that finger moved, right and down (and again)
//! [[step]]
//! release = true     # and lifted
//! [[step]]
//! pinch = ["Milk", 200, 45]  # two fingers put down about these words, moved
//!                    # until they are 200 percent as far apart and turned by
//!                    # 45 degrees clockwise (left out, none), and lifted
//! [[step]]
//! see = "1"          # some text, or a field's value, is these words
//! [[step]]
//! type = "milk"      # typed into the field in focus, where its caret is
//! [[step]]
//! key = "enter"      # or "backspace"; "left", "right", "start" or "end", the
//!                    # caret's moves, and "shift+left"…, selecting
//! [[step]]
//! back = true
//! [[step]]
//! wait = 300         # ms, the app's frames and timers running
//! [[step]]
//! shot = "counted"   # the screen, as tests/goldens.txt has it
//! ```
//!
//! Each test begins anew: an empty store, and shared files of its own,
//! `files`' copied in, of the app's folder.
//!
//! A shot is held to the hash `tests/goldens.txt` gives its name; with
//! `bless`, a new or changed one is written there, once a person has
//! looked at it: each shot is written as a PNG in `target/bek/shots`.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use crate::camera::{Camera, PhoneCameras};
use crate::inspect::{Node, What};
use crate::log::Log;
use crate::options::AppOptions;
use crate::published;
use crate::session::{Action, Origin, Session};
use crate::settings::{FIXED_MILLIS, UTC_OFFSET};
use crate::sharing;
use crate::store::Store;

/// A test as its file has it.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    #[serde(default)]
    about: String,
    locale: Option<String>,
    #[serde(default)]
    dark: bool,
    files: Option<PathBuf>,
    phone: Option<PathBuf>,
    camera: Option<PathBuf>,
    cameras: Option<PhoneCameras>,
    #[serde(default)]
    offers: bool,
    opened_with: Option<String>,
    #[serde(default)]
    shared_with: Vec<String>,
    network: Option<BTreeMap<String, PathBuf>>,
    #[serde(default)]
    times: BTreeMap<String, String>,
    store: Option<PathBuf>,
    #[serde(default)]
    installed: Vec<String>,
    size: Option<String>,
    step: Vec<BTreeMap<String, toml::Value>>,
}

/// How the tests went: each test's name and what went wrong, if anything.
#[derive(Debug, Default)]
pub struct Outcome {
    pub tests: Vec<(String, Option<String>)>,
}

impl Outcome {
    /// Whether every test passed.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.tests.iter().all(|(_, failed)| failed.is_none())
    }
}

/// The tests in `folder`'s `tests/`, of the app `app`; `bless` takes the
/// shots as they are.
///
/// # Errors
///
/// When the tests cannot be read, or the golden file written.
pub fn run(app: &AppOptions, folder: &Path, bless: bool) -> Result<Outcome, String> {
    let tests = folder.join("tests");
    let mut files: Vec<PathBuf> = fs::read_dir(&tests)
        .map_err(|error| format!("{}: {error}", tests.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|extension| extension == "toml"))
        .collect();
    files.sort();
    let goldens_path = tests.join("goldens.txt");
    let mut goldens = Goldens::read(&goldens_path);
    let shots = folder.join("target/bek/shots");
    let mut outcome = Outcome::default();
    for file in files {
        let name = file.file_stem().and_then(|stem| stem.to_str()).unwrap_or("test").to_owned();
        let failed = one(app, &file, (&mut goldens, &shots, bless)).err();
        outcome.tests.push((name, failed));
    }
    if bless {
        goldens.write(&goldens_path)?;
    }
    Ok(outcome)
}

/// The test in `file`: its steps run; what went wrong, if anything.
fn one(
    app: &AppOptions,
    file: &Path,
    (goldens, shots, bless): (&mut Goldens, &Path, bool),
) -> Result<(), String> {
    let text = fs::read_to_string(file).map_err(|error| error.to_string())?;
    let written: Written = toml::from_str(&text).map_err(|error| error.message().to_owned())?;
    let mut settings = app.settings.clone();
    settings.fixed_time = true;
    settings.dark = written.dark;
    if let Some(locale) = &written.locale {
        settings.locale.clone_from(locale);
    }
    if let Some(size) = &written.size {
        (settings.width, settings.height) =
            crate::settings::size(size).ok_or(format!("{size}: a size is like 402x800"))?;
    }
    let folder = file.parent().and_then(Path::parent).unwrap_or(Path::new("."));
    let origin = fresh_origin(app, folder, &written)?;
    let engine = apphost::engine(None).map_err(|error| error.to_string())?;
    let mut session = Session::new(engine, origin, settings, Log::new(false));
    session.settle();
    if let Some(argument) = &written.opened_with {
        session.act(Action::OpenedWith(argument.clone()));
        session.settle();
    }
    if !written.shared_with.is_empty() {
        session.act(Action::Shared(Some(sharing::named(&written.shared_with, folder))));
        session.settle();
    }
    for (number, step) in written.step.iter().enumerate() {
        let done = do_step(&mut session, step, (goldens, shots, bless));
        done.map_err(|why| format!("step {}: {why}", number + 1))?;
        if let Some(failure) = session.failure() {
            return Err(format!("step {}: the app stopped: {failure}", number + 1));
        }
    }
    let _ = written.about;
    Ok(())
}

/// The app's origin for a test that begins anew: an empty store, shared
/// files of its own (`files`' copied in), and the phone the test names,
/// all in a new folder of the temporary one.
fn fresh_origin(app: &AppOptions, folder: &Path, written: &Written) -> Result<Origin, String> {
    let mut origin = crate::origin(app)?;
    let run = std::env::temp_dir().join(format!("bek-check-{}", std::process::id()));
    // The last test's app's store on the disk before it is emptied.
    apphost::flush_stores();
    let _ = fs::remove_dir_all(&run);
    origin.data = run.join("store");
    let shared = run.join("shared");
    for own in apphost::SHARED_FOLDERS {
        fs::create_dir_all(shared.join(own)).map_err(|error| error.to_string())?;
    }
    if let Some(files) = &written.files {
        copy_into(&folder.join(files), &shared)?;
    }
    for (path, time) in &written.times {
        let at = moment(time).ok_or(format!("{time}: a time is like 2026-11-09 08:13"))?;
        changed_at(&shared.join(path), at)?;
    }
    origin.files = Some(shared);
    if let Some(phone) = &written.phone {
        origin.phone = crate::phone::read(Some(&folder.join(phone)), None)?;
    }
    if let Some(camera) = &written.camera {
        let phone = written.cameras.clone().unwrap_or_else(PhoneCameras::all);
        origin.camera = Some(Camera::of(&folder.join(camera), phone)?);
    }
    origin.offers = written.offers;
    if let Some(store) = &written.store {
        let language = written.locale.as_deref().unwrap_or("en").split('-').next();
        let language = language.unwrap_or("en");
        origin.store = Some(Store::open(&folder.join(store), language, &written.installed)?);
    }
    if let Some(network) = &written.network {
        let answers = network.iter().map(|(begins, file)| answer_in(folder, begins, file));
        origin.canned = Some(answers.collect::<Result<_, _>>()?);
    }
    Ok(origin)
}

/// What the network answers for an address that begins with `begins`: the
/// file `file` of the app's folder.
fn answer_in(folder: &Path, begins: &str, file: &Path) -> Result<(String, Vec<u8>), String> {
    let path = folder.join(file);
    let body = fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok((begins.to_owned(), body))
}

/// Everything under `from` copied into `into`, folders made as needed.
fn copy_into(from: &Path, into: &Path) -> Result<(), String> {
    let entries = fs::read_dir(from).map_err(|error| format!("{}: {error}", from.display()))?;
    for entry in entries.flatten() {
        let (path, target) = (entry.path(), into.join(entry.file_name()));
        if path.is_dir() {
            fs::create_dir_all(&target).map_err(|error| error.to_string())?;
            copy_into(&path, &target)?;
        } else {
            fs::copy(&path, &target).map_err(|error| format!("{}: {error}", path.display()))?;
            changed_at(&target, FIXED_MILLIS)?;
        }
    }
    Ok(())
}

/// The file at `path` said to have been changed at `millis`.
fn changed_at(path: &Path, millis: i64) -> Result<(), String> {
    let since = Duration::from_millis(u64::try_from(millis).unwrap_or(0));
    let file = fs::File::options().write(true).open(path);
    file.and_then(|file| file.set_modified(SystemTime::UNIX_EPOCH + since))
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// The moment `YYYY-MM-DD HH:MM` is in Tashkent, in ms since 1970.
fn moment(written: &str) -> Option<i64> {
    let (day, time) = written.split_once(' ')?;
    let number = |digits: &str| digits.parse::<i64>().ok();
    let mut day = day.split('-').map(number);
    let (year, month, day) = (day.next()??, day.next()??, day.next()??);
    let (hour, minute) = time.split_once(':')?;
    // Days since 1970-01-01 (Howard Hinnant's days_from_civil).
    let year = if month <= 2 { year - 1 } else { year };
    let of_era = year.rem_euclid(400);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = year.div_euclid(400) * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year
        - 719_468;
    let minutes = days * 24 * 60 + number(hour)? * 60 + number(minute)? - i64::from(UTC_OFFSET);
    Some(minutes * 60_000)
}

/// One step done, and the app updated and drawn after it.
fn do_step(
    session: &mut Session,
    step: &BTreeMap<String, toml::Value>,
    (goldens, shots, bless): (&mut Goldens, &Path, bool),
) -> Result<(), String> {
    let mut entries = step.iter();
    let (Some((what, value)), None) = (entries.next(), entries.next()) else {
        return Err("a step is one of tap, hold, swipe_left, swipe_right, drag, press, move, \
                    release, pinch, see, type, key, back, wait, shot"
            .to_owned());
    };
    let text = || value.as_str().ok_or(format!("{what} is given words"));
    match what.as_str() {
        "tap" | "hold" | "drag" | "press" | "move" | "pinch" | "swipe_left" | "swipe_right" => {
            touch(session, what, value)?;
        }
        "release" => session.act(Action::Release),
        "see" => seen(&session.nodes(), text()?)?,
        "type" => session.act(Action::Type(text()?.to_owned())),
        "key" => session.act(Action::Key(text()?.parse()?)),
        "back" => session.act(Action::Back),
        "wait" => {
            let ms = value.as_integer().and_then(|ms| u64::try_from(ms).ok());
            wait(session, Duration::from_millis(ms.ok_or("wait is given ms")?));
        }
        "shot" => goldens.check(text()?, session, shots, bless)?,
        other => return Err(format!("no step {other}")),
    }
    session.settle();
    Ok(())
}

/// The middle of what shows `words`, of a field whose placeholder they
/// are, or of what a screen reader names so (a picture, an icon). What is
/// over the page is looked in first: a finger does not reach under it.
fn place_of(nodes: &[Node], words: &str) -> Result<(f32, f32), String> {
    let shows = |node: &Node| match &node.what {
        What::Text { text } => text.trim() == words,
        What::Element { attributes, .. } => attributes
            .iter()
            .any(|(name, value)| (name == "placeholder" || name == "aria-label") && value == words),
    };
    let first = |nodes: &[Node]| nodes.iter().filter(|node| shows(node)).find_map(|node| node.rect);
    let rect = first(over(nodes)).or_else(|| first(nodes));
    let [x, y, width, height] = rect.ok_or(format!("nothing on the page says \"{words}\""))?;
    Ok((x + width / 2.0, y + height / 2.0))
}

/// What is over the whole page, the last of it: a sheet's nodes, a
/// question's; none when nothing is.
fn over(nodes: &[Node]) -> &[Node] {
    let is_over = |node: &Node| {
        matches!(&node.what, What::Element { tag, .. }
            if ["x-over", "x-sheet", "x-dialog"].contains(&tag.as_str()))
    };
    let Some(at) = nodes.iter().rposition(is_over) else {
        return &[];
    };
    let within = &nodes[at + 1..];
    let end = within.iter().position(|node| node.depth <= nodes[at].depth);
    &within[..end.unwrap_or(within.len())]
}

/// A step of a finger: a tap, a hold, or a move from the words it is given.
fn touch(session: &mut Session, what: &str, value: &toml::Value) -> Result<(), String> {
    let words = || value.as_str().ok_or(format!("{what} is given words"));
    match what {
        "tap" => {
            let (x, y) = place_of(&session.nodes(), words()?)?;
            session.act(Action::Tap { x, y });
        }
        "hold" => {
            let (x, y) = place_of(&session.nodes(), words()?)?;
            session.act(Action::Hold { x, y });
        }
        "drag" => {
            let (words, moves) = dragged(value).ok_or("drag is given words, right and down")?;
            let (x, y) = place_of(&session.nodes(), words)?;
            put_and_moved(session, (x, y), &moves);
        }
        "press" => {
            let (x, y) = place_of(&session.nodes(), words()?)?;
            session.act(Action::Press { x, y });
        }
        "move" => {
            let moves = value.as_array().and_then(|moves| moved_by(moves));
            move_finger(session, &moves.ok_or("move is given right and down")?);
        }
        "pinch" => {
            let given = pinched(value).ok_or("pinch is given words, percent and degrees")?;
            let (words, percent, turn) = given;
            let (x, y) = place_of(&session.nodes(), words)?;
            session.act(Action::Pinch { x, y, scale: percent / 100.0, turn });
        }
        "swipe_left" | "swipe_right" => {
            let from = place_of(&session.nodes(), words()?)?;
            let half = session.settings().width as f32 / 2.0;
            let half = if what == "swipe_left" { -half } else { half };
            put_and_moved(session, from, &[(half / 4.0, 0.0), (half * 3.0 / 4.0, 0.0)]);
        }
        _ => {}
    }
    Ok(())
}

/// The words, and how far right and down each move goes, a `drag` step is
/// given.
fn dragged(value: &toml::Value) -> Option<(&str, Vec<(f32, f32)>)> {
    let (words, moves) = value.as_array()?.split_first()?;
    Some((words.as_str()?, moved_by(moves)?))
}

/// The words, how many percent as far apart two fingers go and how many
/// degrees they turn, a `pinch` step is given.
fn pinched(value: &toml::Value) -> Option<(&str, f32, f32)> {
    let (words, percent, turn) = match value.as_array()?.as_slice() {
        [words, percent] => (words, percent, 0.0),
        [words, percent, turn] => (words, percent, far(turn)?),
        _ => return None,
    };
    Some((words.as_str()?, far(percent).filter(|to| *to > 0.0)?, turn))
}

/// Moves right and down, a pair of numbers each; at least one.
fn moved_by(moves: &[toml::Value]) -> Option<Vec<(f32, f32)>> {
    let moves = moves.chunks(2).map(|by| Some((far(by.first()?)?, far(by.get(1)?)?)));
    moves.collect::<Option<Vec<_>>>().filter(|moves| !moves.is_empty())
}

fn far(value: &toml::Value) -> Option<f32> {
    value.as_integer().and_then(|by| i16::try_from(by).ok()).map(f32::from)
}

/// A finger put down at `(x, y)`, moved by each of `moves`, and lifted.
fn put_and_moved(session: &mut Session, (x, y): (f32, f32), moves: &[(f32, f32)]) {
    session.act(Action::Press { x, y });
    move_finger(session, moves);
    session.act(Action::Release);
}

/// The finger put down moved by each of `moves`, right and down.
fn move_finger(session: &mut Session, moves: &[(f32, f32)]) {
    for &(dx, dy) in moves {
        let (x, y) = session.finger();
        let (x, y) = (x + dx, y + dy);
        session.act(Action::Drag { x, y, dx, dy });
        // The app follows the finger as it goes: what it does of one move
        // may be under the next.
        session.settle();
    }
}

/// Whether some text of the page, or a field's value, is `words`.
fn seen(nodes: &[Node], words: &str) -> Result<(), String> {
    let says = |node: &Node| match &node.what {
        What::Text { text } => text.trim() == words,
        What::Element { value, .. } => value.as_deref() == Some(words),
    };
    // A node with no box (a page kept out of sight under another) is not seen.
    let shown = || nodes.iter().filter(|node| node.rect.is_some());
    if shown().any(says) {
        return Ok(());
    }
    let texts: Vec<&str> = shown()
        .filter_map(|node| match &node.what {
            What::Text { text } if !text.trim().is_empty() => Some(text.trim()),
            _ => None,
        })
        .collect();
    Err(format!("\"{words}\" is not on the page, which says: {}", texts.join(" | ")))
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

/// The shots' hashes by their names, as `tests/goldens.txt` has them, a
/// line each.
struct Goldens {
    hashes: BTreeMap<String, String>,
}

impl Goldens {
    fn read(path: &Path) -> Self {
        let text = fs::read_to_string(path).unwrap_or_default();
        let hashes = text
            .lines()
            .filter_map(|line| line.split_once(' '))
            .map(|(name, hash)| (name.to_owned(), hash.trim().to_owned()))
            .collect();
        Self { hashes }
    }

    fn write(&self, path: &Path) -> Result<(), String> {
        let text = self.hashes.iter().fold(String::new(), |mut text, (name, hash)| {
            let _ = writeln!(text, "{name} {hash}");
            text
        });
        fs::write(path, text).map_err(|error| format!("{}: {error}", path.display()))
    }

    /// The screen as the shot `name`: written as a PNG in `shots`, its hash
    /// held to the golden one, or taken as it with `bless`.
    fn check(
        &mut self,
        name: &str,
        session: &Session,
        shots: &Path,
        bless: bool,
    ) -> Result<(), String> {
        let png = shots.join(format!("{name}.png"));
        fs::create_dir_all(shots).map_err(|error| error.to_string())?;
        fs::write(&png, published::png(session.screen())).map_err(|error| error.to_string())?;
        let hash = published::golden_hash(session.screen());
        if bless {
            self.hashes.insert(name.to_owned(), hash);
            return Ok(());
        }
        match self.hashes.get(name) {
            Some(golden) if *golden == hash => Ok(()),
            Some(_) => Err(format!("the shot {name} changed: see {}", png.display())),
            None => Err(format!("no golden for {name}: look at {}, then --bless", png.display())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_files_time_is_written_as_the_phones_clock_shows_it() {
        assert_eq!(moment("2026-11-10 12:00"), Some(FIXED_MILLIS));
        assert_eq!(moment("1970-01-01 05:00"), Some(0));
        assert_eq!(moment("2026-11-10"), None);
    }

    #[test]
    fn words_are_seen_only_where_they_are_laid_out() {
        let text = |rect| Node {
            id: 1,
            depth: 0,
            what: What::Text { text: "Lake".to_owned() },
            rect,
            style: String::new(),
        };
        assert!(seen(&[text(Some([0.0, 0.0, 40.0, 20.0]))], "Lake").is_ok());
        assert!(seen(&[text(None)], "Lake").is_err());
    }
}
