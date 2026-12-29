//! What the preview is asked to do, read from its command line.

use std::path::PathBuf;
use std::time::Duration;

use crate::session::Action;
use crate::settings::{self, Settings};

pub const USAGE: &str = "\
usage:
  bek-preview <app.wasm> [options]                       the app, live in a browser
  bek-preview shot <app.wasm> <out.png> [options] [step]...   one screen, after the steps

options:
  --port <n>          the page's port on 127.0.0.1 (7300)
  --manifest <file>   the app's manifest.toml (else its package's own, else the one above it)
  --data <folder>     where the app keeps its store (else one in the temporary folder)
  --size <WxH>        the page's size (402x800: a phone's, without its bars)
  --dark              the dark theme
  --locale <tag>      the phone's language (en-US)
  --text-size <n>     the text's size, in percent (100), as a phone's font size setting
  --fonts <folder>    the fonts of emoji and of the letters the phone's own typefaces have
                      not (else this computer's Noto fonts, if it has them)
  --density <n>       the screen's pixels a pixel of the page is, in percent (100): 325
  --fixed-time        time stands still at the phone's test moment (always, for shot)
  --phone <file>      the phone's contacts, calls and messages, JSON (bek-preview's phone.rs)
  --place <lat,lon>   where the phone is, degrees north and east
  --files <folder>    the phone's shared files (else a folder beside the app's store)
  --camera <picture>  what the phone's camera sees (else it has none)
  --offers            the phone's pickers and wallpaper are there (nothing is picked)
  --store <folder>    the repository a Store app is shown, as `bek-app index` made it
  --installed <a,b>   the apps installed from it: notes, or notes=0.1.0; notes@62 is on its
                      way, 62 percent of it here, notes@62- held there, notes@! did not come,
                      and @! is a repository that did not answer
  --system <a,b>      the phone a Settings app is on, an invented one: phone, and what is
                      up with it (bek-preview's system.rs)
  --open <argument>   shown as another app opened it, with this
  --share <what>      as another app shared this with it: a file, or words (more than one,
                      each with its own --share)
  --tree              shot: the page's nodes printed after the steps

steps (shot):
  tap:X,Y   hold:X,Y   scroll:X,Y,DX,DY   press:X,Y   drag:X,Y,DX,DY   release
  pinch:X,Y,SCALE[,TURN]   back   type:TEXT   wait:MS
  key:enter|backspace|left|right|start|end (the last four with shift+ to select)";

/// The port the page is on when none is named.
const DEFAULT_PORT: u16 = 7300;

/// Where a computer has the fonts the phone has (Noto, its emoji among
/// them): Debian's folder and Ubuntu's, Arch's, Fedora's.
const NOTO: [&str; 3] = [
    "/usr/share/fonts/truetype/noto",
    "/usr/share/fonts/noto",
    "/usr/share/fonts/google-noto-color-emoji-fonts",
];

/// What to do.
#[derive(Debug, PartialEq)]
pub enum Command {
    /// The app live, on a page of a server on this computer.
    Serve { app: AppOptions, port: u16 },
    /// One screen, after the steps, written to a PNG.
    Shot { app: AppOptions, out: PathBuf, steps: Vec<Step>, tree: bool },
}

/// Which app, how it is shown, and the phone's services it is given.
#[derive(Debug, Default, PartialEq)]
pub struct AppOptions {
    pub component: PathBuf,
    pub manifest: Option<PathBuf>,
    pub data: Option<PathBuf>,
    pub settings: Settings,
    /// The fonts behind the phone's own typefaces, emoji among them; none
    /// for a test, whose screens are the same on every computer.
    pub fonts: Option<PathBuf>,
    /// The file of the phone's contacts, calls and messages; where the
    /// phone is; and its shared files.
    pub phone: Option<PathBuf>,
    pub place: Option<(f64, f64)>,
    pub files: Option<PathBuf>,
    /// The picture its camera sees; and whether its pickers and wallpaper
    /// are said to be there.
    pub camera: Option<PathBuf>,
    pub offers: bool,
    /// The folder of the repository its store reads, and the apps
    /// installed from it.
    pub store: Option<PathBuf>,
    pub installed: Vec<String>,
    /// What is true of the phone a Settings app is on, of
    /// `system::WORDS`; and what it is opened with.
    pub system: Vec<String>,
    pub opened_with: Option<String>,
    /// What another app shares with it: files that are there, and words.
    pub shared_with: Vec<String>,
}

/// A step of a shot.
#[derive(Debug, PartialEq)]
pub enum Step {
    Act(Action),
    /// The app left to run for a while: its frames and timers.
    Wait(Duration),
}

/// Everything given on the command line but leading words: the options.
#[derive(Default)]
struct Read {
    positional: Vec<String>,
    port: Option<u16>,
    manifest: Option<PathBuf>,
    data: Option<PathBuf>,
    settings: Settings,
    fonts: Option<PathBuf>,
    tree: bool,
    phone: Option<PathBuf>,
    place: Option<(f64, f64)>,
    files: Option<PathBuf>,
    camera: Option<PathBuf>,
    offers: bool,
    store: Option<PathBuf>,
    installed: Vec<String>,
    system: Vec<String>,
    opened_with: Option<String>,
    shared_with: Vec<String>,
}

/// Reads the command line, the program's name left out.
///
/// # Errors
///
/// When it is not one `USAGE` describes; the error says what is wrong.
pub fn parse(arguments: &[String]) -> Result<Command, String> {
    let (shot, rest) = match arguments.split_first() {
        Some((first, rest)) if first == "shot" => (true, rest),
        Some((first, rest)) if first == "serve" => (false, rest),
        _ => (false, arguments),
    };
    let read = read(rest)?;
    let mut positional = read.positional.into_iter();
    let component = positional.next().ok_or("which app? name its .wasm")?.into();
    let mut app = AppOptions {
        component,
        manifest: read.manifest,
        data: read.data,
        settings: read.settings,
        fonts: read.fonts.or_else(noto),
        phone: read.phone,
        place: read.place,
        files: read.files,
        camera: read.camera,
        offers: read.offers,
        store: read.store,
        installed: read.installed,
        system: read.system,
        opened_with: read.opened_with,
        shared_with: read.shared_with,
    };
    if !shot {
        if let Some(extra) = positional.next() {
            return Err(format!("{extra}: one app at a time"));
        }
        return Ok(Command::Serve { app, port: read.port.unwrap_or(DEFAULT_PORT) });
    }
    let out = positional.next().ok_or("where does the shot go? name a .png")?.into();
    let steps = positional.map(|step| self::step(&step)).collect::<Result<_, _>>()?;
    app.settings.fixed_time = true;
    Ok(Command::Shot { app, out, steps, tree: read.tree })
}

/// This computer's folder of Noto fonts; none without one.
fn noto() -> Option<PathBuf> {
    NOTO.map(PathBuf::from).into_iter().find(|folder| folder.is_dir())
}

fn read(arguments: &[String]) -> Result<Read, String> {
    let mut read = Read::default();
    let mut arguments = arguments.iter();
    while let Some(argument) = arguments.next() {
        let mut value = || arguments.next().ok_or(format!("{argument} needs a value"));
        match argument.as_str() {
            "--port" => read.port = Some(value()?.parse().map_err(|_| "a port is a number")?),
            "--manifest" => read.manifest = Some(value()?.into()),
            "--data" => read.data = Some(value()?.into()),
            "--phone" => read.phone = Some(value()?.into()),
            "--files" => read.files = Some(value()?.into()),
            "--camera" => read.camera = Some(value()?.into()),
            "--offers" => read.offers = true,
            "--store" => read.store = Some(value()?.into()),
            "--installed" => read.installed.extend(value()?.split(',').map(str::to_owned)),
            "--system" => read.system.extend(value()?.split(',').map(str::to_owned)),
            "--open" => read.opened_with = Some(value()?.clone()),
            "--share" => read.shared_with.push(value()?.clone()),
            "--size" | "--locale" | "--text-size" | "--place" | "--density" | "--fonts" => {
                described(&mut read, argument, value()?)?;
            }
            "--dark" => read.settings.dark = true,
            "--fixed-time" => read.settings.fixed_time = true,
            "--tree" => read.tree = true,
            "-h" | "--help" => return Err(USAGE.to_owned()),
            option if option.starts_with("--") => return Err(format!("no option {option}")),
            _ => read.positional.push(argument.clone()),
        }
    }
    Ok(read)
}

/// An option whose value says something of its own: the page's size, the
/// language, the text's size, the folder of its fonts, or the phone's place.
fn described(read: &mut Read, option: &str, value: &str) -> Result<(), String> {
    match option {
        "--size" => {
            (read.settings.width, read.settings.height) =
                settings::size(value).ok_or(format!("{value}: a size is like 402x800"))?;
        }
        "--density" => {
            let density = value.parse().ok().filter(|density| (50..=500).contains(density));
            read.settings.density = density.ok_or(format!("{value}: a density is 50 to 500"))?;
        }
        "--locale" if settings::is_locale(value) => value.clone_into(&mut read.settings.locale),
        "--locale" => return Err(format!("{value} is not a language tag")),
        "--fonts" => {
            let folder = Some(PathBuf::from(value)).filter(|folder| folder.is_dir());
            read.fonts = Some(folder.ok_or(format!("{value}: no folder of fonts"))?);
        }
        "--text-size" => {
            read.settings.text_size =
                settings::text_size(value).ok_or(format!("{value}: a text size is 50 to 300"))?;
        }
        _ => {
            let place = crate::phone::place(value);
            read.place = Some(place.ok_or(format!("{value}: a place is like 41.31,69.28"))?);
        }
    }
    Ok(())
}

/// A step: `tap:X,Y`, `hold:X,Y`, `scroll:X,Y,DX,DY`, `press:X,Y` (a finger
/// put down and kept), `drag:X,Y,DX,DY` (moved), `release` (lifted),
/// `pinch:X,Y,SCALE` or `pinch:X,Y,SCALE,TURN` (two fingers about a place,
/// moved to so many times as far apart and turned by so many degrees), `back`, `type:TEXT`, `key:K` or `wait:MS`.
fn step(text: &str) -> Result<Step, String> {
    let (word, rest) = text.split_once(':').unwrap_or((text, ""));
    let numbers = || -> Result<Vec<f32>, String> {
        rest.split(',')
            .map(|number| number.trim().parse::<f32>().ok().filter(|number| number.is_finite()))
            .collect::<Option<_>>()
            .ok_or(format!("{text}: the numbers of a step"))
    };
    let action = match (word, numbers().as_deref()) {
        ("tap", Ok(&[x, y])) => Action::Tap { x, y },
        ("hold", Ok(&[x, y])) => Action::Hold { x, y },
        ("scroll", Ok(&[x, y, dx, dy])) => Action::Scroll { x, y, dx, dy },
        ("drag", Ok(&[x, y, dx, dy])) => Action::Drag { x, y, dx, dy },
        ("press", Ok(&[x, y])) => Action::Press { x, y },
        ("pinch", Ok(&[x, y, scale])) if scale > 0.0 => Action::Pinch { x, y, scale, turn: 0.0 },
        ("pinch", Ok(&[x, y, scale, turn])) if scale > 0.0 => Action::Pinch { x, y, scale, turn },
        ("release", _) if rest.is_empty() => Action::Release,
        ("back", _) if rest.is_empty() => Action::Back,
        ("type", _) => Action::Type(rest.to_owned()),
        ("key", _) => Action::Key(rest.parse()?),
        ("wait", _) => {
            let millis = rest.parse().map_err(|_| format!("{text}: wait:MS"))?;
            return Ok(Step::Wait(Duration::from_millis(millis)));
        }
        _ => return Err(format!("{text}: no such step")),
    };
    Ok(Step::Act(action))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::Key;

    fn parsed(line: &str) -> Result<Command, String> {
        parse(&line.split_whitespace().map(str::to_owned).collect::<Vec<_>>())
    }

    #[test]
    fn an_app_alone_is_served_on_the_default_port() {
        let Ok(Command::Serve { app, port }) = parsed("app.wasm --dark") else {
            panic!("serve");
        };
        assert_eq!(app.component, PathBuf::from("app.wasm"));
        assert!(app.settings.dark);
        assert!(!app.settings.fixed_time);
        assert_eq!(port, DEFAULT_PORT);
        assert_eq!(app.fonts, noto(), "this computer's");
    }

    #[test]
    fn fonts_named_are_taken_before_this_computers() {
        let folder = std::env::temp_dir();
        let Ok(Command::Shot { app, .. }) =
            parsed(&format!("shot app.wasm out.png --fonts {}", folder.display()))
        else {
            panic!("shot");
        };
        assert_eq!(app.fonts, Some(folder));
    }

    #[test]
    fn what_is_shared_with_an_app_is_named_one_by_one() {
        let Ok(Command::Serve { app, .. }) = parsed("app.wasm --share Hello --share a.jpg") else {
            panic!("serve");
        };
        assert_eq!(app.shared_with, ["Hello", "a.jpg"]);
    }

    #[test]
    fn a_shot_has_its_steps_in_order_and_time_standing_still() {
        let line = "shot app.wasm out.png --size 360x740 tap:10,20 hold:10,20 wait:50 type:hi \
                    key:enter back";
        let Ok(Command::Shot { app, out, steps, tree }) = parsed(line) else {
            panic!("shot");
        };
        assert_eq!(out, PathBuf::from("out.png"));
        assert!(app.settings.fixed_time && !tree);
        assert_eq!((app.settings.width, app.settings.height), (360, 740));
        assert_eq!(
            steps,
            [
                Step::Act(Action::Tap { x: 10.0, y: 20.0 }),
                Step::Act(Action::Hold { x: 10.0, y: 20.0 }),
                Step::Wait(Duration::from_millis(50)),
                Step::Act(Action::Type("hi".to_owned())),
                Step::Act(Action::Key(Key::Enter)),
                Step::Act(Action::Back),
            ]
        );
    }

    #[test]
    fn a_finger_is_put_down_moved_and_lifted_and_two_are_moved_apart() {
        let shot = parsed(
            "shot app.wasm out.png press:1,2 drag:3,4,2,2 release pinch:5,6,1.5 pinch:5,6,1,-30",
        );
        let Ok(Command::Shot { steps, .. }) = shot else {
            panic!("a shot");
        };
        let actions = [
            Action::Press { x: 1.0, y: 2.0 },
            Action::Drag { x: 3.0, y: 4.0, dx: 2.0, dy: 2.0 },
            Action::Release,
            Action::Pinch { x: 5.0, y: 6.0, scale: 1.5, turn: 0.0 },
            Action::Pinch { x: 5.0, y: 6.0, scale: 1.0, turn: -30.0 },
        ];
        assert_eq!(steps, actions.map(Step::Act));
    }

    #[test]
    fn what_is_not_understood_is_refused_with_why() {
        assert!(parsed("").is_err());
        assert!(parsed("a.wasm b.wasm").is_err());
        assert!(parsed("app.wasm --port").is_err());
        assert!(parsed("app.wasm --colour red").is_err());
        assert!(parsed("app.wasm --fonts /no/such/folder").is_err());
        assert!(parsed("shot app.wasm out.png tap:1").is_err());
        assert!(parsed("shot app.wasm out.png pinch:1,2,0").is_err());
        assert!(parsed("shot app.wasm").is_err());
    }
}
