//! The SDK's tasks, as `cargo xtask <task>`:
//!
//! - `check`: formatting, lints (warnings refused) and unit tests, as every
//!   change must pass them;
//! - `examples`: the example apps built as `bek-app build` builds them,
//!   each put in `target/examples` as `<name>.component.wasm`, its own
//!   files (`ui/`, `i18n/`) and its manifest packed in, as the phone and
//!   the preview take them; the C one only when `WASI_SDK_PATH` names
//!   wasi-sdk.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const USAGE: &str = "usage: cargo xtask check | examples";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let result = match arguments.as_slice() {
        ["check"] => check(),
        ["examples"] => examples().map(|built| {
            for component in built {
                println!("{}", component.display());
            }
        }),
        _ => Err(USAGE.into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("xtask: {error}");
            ExitCode::FAILURE
        }
    }
}

/// The repository's folder: the one above this crate's.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("xtask is in the repository").to_owned()
}

fn cargo() -> Command {
    Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()))
}

fn check() -> Result<()> {
    let steps: [&[&str]; 3] = [
        &["fmt", "--all", "--check"],
        &["clippy", "--workspace", "--all-targets", "--quiet", "--", "--deny", "warnings"],
        &["test", "--workspace", "--quiet"],
    ];
    for step in steps {
        if !cargo().current_dir(root()).args(step).status()?.success() {
            return Err(format!("cargo {} failed", step.join(" ")).into());
        }
    }
    println!("xtask: formatted, lint-free and tested");
    Ok(())
}

/// Every example built by `bek-app`'s library, as `bek-app build` builds
/// an app; the packages, copied into `target/examples`.
fn examples() -> Result<Vec<PathBuf>> {
    let root = root();
    let out = root.join("target/examples");
    fs::create_dir_all(&out)?;
    let mut built = Vec::new();
    for entry in fs::read_dir(root.join("examples"))? {
        let folder = entry?.path();
        let c = bek_app::build::language(&folder)? == bek_app::build::Language::C;
        if c && std::env::var_os("WASI_SDK_PATH").is_none() {
            println!("xtask: {} needs wasi-sdk: WASI_SDK_PATH names none", folder.display());
            continue;
        }
        let package = bek_app::build::build(&folder)?.package;
        let name = folder.file_name().and_then(|name| name.to_str()).ok_or("an example's name")?;
        let component = out.join(format!("{name}.component.wasm"));
        fs::copy(package, &component)?;
        built.push(component);
    }
    Ok(built)
}
