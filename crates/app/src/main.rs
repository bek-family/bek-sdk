//! `bek-app`'s command line (the library's documentation says what each
//! command does).

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use bek_app::build::{self, Language};
use bek_app::new::{self, New};
use bek_app::{lint, pack};

const USAGE: &str = "\
usage:
  bek-app new <name> [--lang rust|c] [--title <words>] [--sdk <folder>]   a new app, in a folder of its name
  bek-app build [<folder>]                  its package, unsigned: target/bek/<name>.wasm
  bek-app preview [<folder>] [options]      built and shown live (bek-preview's options)
  bek-app test [<folder>] [--bless]         built, and its tests/*.toml run headless
  bek-app lint [<folder>]                   the rules every Bek OS app keeps
  bek-app pack [<folder>] --key <file>      built and signed: target/bek/<name>-<version>.wasm
  bek-app key <file>                        a new publisher's key, its publisher's id said
  bek-app index <folder> --key <file>       a store's repository: its packages listed and signed

The folder is the app's, where its manifest.toml is (the current one).
--sdk takes bek-sdk from a folder of this computer rather than its repository
(Rust). A C app is built with wasi-sdk, which WASI_SDK_PATH names; a Python
app (src/app.py) with componentize-py, which COMPONENTIZE_PY names (else the
one on the path); a C# app (a .csproj) with the .NET SDK, which DOTNET names
(else the one on the path).";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match run(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("bek-app: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(arguments: &[String]) -> Result<(), String> {
    let Some((command, rest)) = arguments.split_first() else {
        return Err(USAGE.to_owned());
    };
    match command.as_str() {
        "new" => new_app(rest),
        "build" => {
            let built = build::build(&folder(rest)?)?;
            println!("{}", built.package.display());
            Ok(())
        }
        "preview" => preview(rest),
        "test" => test(rest),
        "lint" => lint_app(rest),
        "pack" => pack_app(rest),
        "index" => {
            let key = option(rest, "--key").ok_or("whose key signs it? --key <file>")?;
            let folder = rest.first().filter(|word| !word.starts_with("--")).ok_or(USAGE)?;
            let folder = Path::new(folder);
            let key = pack::index(folder, Path::new(key))?;
            println!("bek-app: {} indexed; the repository's key is {key}", folder.display());
            Ok(())
        }
        "key" => {
            let [file] = rest else { return Err(USAGE.to_owned()) };
            let id = pack::new_key(Path::new(file))?;
            println!("bek-app: a new key in {file}; its publisher is {id}. Keep it secret.");
            Ok(())
        }
        "-h" | "--help" | "help" => {
            println!("{USAGE}");
            Ok(())
        }
        other => Err(format!("no command {other}\n{USAGE}")),
    }
}

/// The app's folder: the first word of `rest` that is no option, else the
/// current one.
fn folder(rest: &[String]) -> Result<PathBuf, String> {
    let named = rest.first().filter(|word| !word.starts_with("--"));
    let folder = named.map_or_else(|| PathBuf::from("."), PathBuf::from);
    if !folder.join(package::Manifest::FILE).exists() {
        return Err(format!("{}: no manifest.toml, so no app", folder.display()));
    }
    Ok(folder)
}

/// The value of `option` in `rest`.
fn option<'a>(rest: &'a [String], option: &str) -> Option<&'a str> {
    let at = rest.iter().position(|word| word == option)?;
    rest.get(at + 1).map(String::as_str)
}

fn new_app(rest: &[String]) -> Result<(), String> {
    let name = rest.first().filter(|word| !word.starts_with("--")).ok_or(USAGE)?;
    let title = option(rest, "--title").map_or_else(|| new::title_of(name), str::to_owned);
    let sdk = option(rest, "--sdk").map(Path::new);
    let language = match option(rest, "--lang").unwrap_or("rust") {
        "rust" => Language::Rust,
        "c" => Language::C,
        other => return Err(format!("no template for {other}: rust or c")),
    };
    let new = New { name, title: &title, language, sdk };
    let folder = new::new(Path::new("."), &new)?;
    println!("bek-app: {} made; `cd {name} && bek-app preview`", folder.display());
    Ok(())
}

fn preview(rest: &[String]) -> Result<(), String> {
    let folder = folder(rest)?;
    let built = build::build(&folder)?;
    let skip = usize::from(rest.first().is_some_and(|word| !word.starts_with("--")));
    let mut arguments = vec![built.package.to_string_lossy().into_owned()];
    arguments.extend(rest[skip..].iter().cloned());
    preview::run(&arguments)
}

fn test(rest: &[String]) -> Result<(), String> {
    let folder = folder(rest)?;
    let built = build::build(&folder)?;
    let bless = rest.iter().any(|word| word == "--bless");
    let app = preview::options::AppOptions {
        component: built.package,
        ..preview::options::AppOptions::default()
    };
    let outcome = preview::check::run(&app, &folder, bless)?;
    for (name, failed) in &outcome.tests {
        match failed {
            None => println!("bek-app: {name}: passed"),
            Some(why) => println!("bek-app: {name}: FAILED: {why}"),
        }
    }
    if outcome.passed() { Ok(()) } else { Err("a test failed".to_owned()) }
}

fn lint_app(rest: &[String]) -> Result<(), String> {
    let found = lint::lint(&folder(rest)?)?;
    for problem in &found {
        println!("{problem}");
    }
    if found.is_empty() {
        println!("bek-app: it keeps every rule");
        Ok(())
    } else {
        Err(format!("{} broken", found.len()))
    }
}

fn pack_app(rest: &[String]) -> Result<(), String> {
    let key = option(rest, "--key").ok_or("whose key signs it? --key <file>")?;
    let built = build::build(&folder(rest)?)?;
    let signed = pack::pack(&built, Path::new(key))?;
    println!("{}", signed.display());
    Ok(())
}
