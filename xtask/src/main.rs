//! The SDK's tasks, as `cargo xtask <task>`:
//!
//! - `check`: formatting, lints (warnings refused) and unit tests, as every
//!   change must pass them;
//! - `examples`: the example apps built for WebAssembly, each put in
//!   `target/examples` as `<name>.component.wasm` with its manifest and
//!   its own files (`ui/`, `i18n/`) packed in, as the phone and the
//!   preview take them.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use package::Manifest;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const USAGE: &str = "usage: cargo xtask check | examples";
/// The apps' target: WebAssembly components with WASI 0.2.
const APP_TARGET: &str = "wasm32-wasip2";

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

/// Every example built; the components' paths.
fn examples() -> Result<Vec<PathBuf>> {
    let root = root();
    let out = root.join("target/examples");
    fs::create_dir_all(&out)?;
    let mut built = Vec::new();
    for entry in fs::read_dir(root.join("examples"))? {
        let folder = entry?.path();
        let name = folder.file_name().and_then(|name| name.to_str()).ok_or("an example's name")?;
        let status = cargo()
            .current_dir(&folder)
            .args(["build", "--quiet", "--release", "--target", APP_TARGET])
            .status()?;
        if !status.success() {
            return Err(format!("{} did not build", folder.display()).into());
        }
        let component = out.join(format!("{name}.component.wasm"));
        let manifest = Manifest::parse(&fs::read_to_string(folder.join(Manifest::FILE))?)?;
        let bare = fs::read(folder.join(format!("target/{APP_TARGET}/release/{name}.wasm")))?;
        let files = package::resources::in_folder(&folder)?;
        let carrying = package::resources::with_resources(&bare, &files)?;
        fs::write(&component, package::with_manifest(&carrying, &manifest.packed())?)?;
        built.push(component);
    }
    Ok(built)
}
