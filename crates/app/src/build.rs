//! An app built: its code as a WebAssembly component of the phone's world,
//! and its own files (`ui/`, `i18n/`) and its manifest packed in, as
//! `target/bek/<name>.wasm` of its folder, unsigned: what the preview
//! shows, and what `pack` signs. Rust is built by cargo for
//! `wasm32-wasip2`; C by wasi-sdk's clang (`c`); Python by componentize-py
//! (`python`); C# by the .NET SDK, componentize-dotnet's (`csharp`).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use package::{Manifest, resources};

/// The tools a build needs more than cargo: wasi-sdk's folder, for C;
/// componentize-py, for Python; the .NET SDK's `dotnet`, for C#.
#[derive(Clone, Debug, Default)]
pub struct Tools {
    pub wasi_sdk: Option<PathBuf>,
    pub componentize_py: Option<PathBuf>,
    pub dotnet: Option<PathBuf>,
}

impl Tools {
    /// The tools as this computer's environment names them:
    /// `WASI_SDK_PATH`; `COMPONENTIZE_PY` and `DOTNET`, else the ones on the
    /// path.
    #[must_use]
    pub fn from_env() -> Self {
        Self {
            wasi_sdk: std::env::var_os("WASI_SDK_PATH").map(PathBuf::from),
            componentize_py: crate::python::from_env(),
            dotnet: crate::csharp::from_env(),
        }
    }
}

/// An app built: its manifest, and its package.
pub struct Built {
    pub manifest: Manifest,
    pub package: PathBuf,
}

/// What an app is written in, by the files of its folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    /// It has a `Cargo.toml`.
    Rust,
    /// Its `src/` has `.c` files.
    C,
    /// Its `src/` has `app.py`.
    Python,
    /// It has a `.csproj`.
    CSharp,
}

/// The app's `manifest.toml`, read.
///
/// # Errors
///
/// When there is none, or it is wrong.
pub fn manifest(folder: &Path) -> Result<Manifest, String> {
    let path = folder.join(Manifest::FILE);
    let text = fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    Manifest::parse(&text).map_err(|error| format!("{}: {error}", path.display()))
}

/// What the app in `folder` is written in.
///
/// # Errors
///
/// When it is written in nothing `bek-app` builds.
pub fn language(folder: &Path) -> Result<Language, String> {
    if folder.join("Cargo.toml").exists() {
        return Ok(Language::Rust);
    }
    if folder.join("src").join(format!("{}.py", crate::python::MODULE)).exists() {
        return Ok(Language::Python);
    }
    if crate::csharp::project(folder).is_some() {
        return Ok(Language::CSharp);
    }
    let sources = fs::read_dir(folder.join("src")).into_iter().flatten().flatten();
    if sources.into_iter().any(|entry| entry.path().extension().is_some_and(|ext| ext == "c")) {
        return Ok(Language::C);
    }
    Err(format!("{}: no Cargo.toml, no .c in src/, no src/app.py and no .csproj", folder.display()))
}

/// The app in `folder` built and packed, with the tools the environment
/// names.
///
/// # Errors
///
/// When its manifest is wrong, its code does not build, or its files
/// cannot be packed.
pub fn build(folder: &Path) -> Result<Built, String> {
    build_with(folder, &Tools::from_env())
}

/// The app in `folder` built and packed, with `tools`.
///
/// # Errors
///
/// As `build`.
pub fn build_with(folder: &Path, tools: &Tools) -> Result<Built, String> {
    let manifest = manifest(folder)?;
    let component = match language(folder)? {
        Language::Rust => rust(folder)?,
        Language::C => crate::c::build(folder, &manifest.name, tools.wasi_sdk.as_deref())?,
        Language::Python => {
            crate::python::build(folder, &manifest.name, tools.componentize_py.as_deref())?
        }
        Language::CSharp => crate::csharp::build(folder, tools.dotnet.as_deref())?,
    };
    let code = fs::read(&component).map_err(|error| format!("{}: {error}", component.display()))?;
    let files = resources::in_folder(folder)?;
    let carrying = resources::with_resources(&code, &files)?;
    let packed = package::with_manifest(&carrying, &manifest.packed())?;
    let out = folder.join("target/bek");
    fs::create_dir_all(&out).map_err(|error| format!("{}: {error}", out.display()))?;
    let package = out.join(format!("{}.wasm", manifest.name));
    fs::write(&package, packed).map_err(|error| format!("{}: {error}", package.display()))?;
    Ok(Built { manifest, package })
}

/// The Rust app in `folder` built by cargo; its component, as cargo says
/// it wrote it.
fn rust(folder: &Path) -> Result<PathBuf, String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let output = Command::new(cargo)
        .current_dir(folder)
        .args(["build", "--release", "--target", "wasm32-wasip2", "--message-format=json"])
        .stderr(Stdio::inherit())
        .output()
        .map_err(|error| format!("cargo: {error}"))?;
    if !output.status.success() {
        return Err("it did not build".to_owned());
    }
    let said = String::from_utf8_lossy(&output.stdout);
    said.lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|message| message["reason"] == "compiler-artifact")
        .filter(|message| message["target"]["kind"].to_string().contains("cdylib"))
        .filter_map(|message| message["filenames"].as_array().cloned())
        .flatten()
        .filter_map(|file| file.as_str().map(PathBuf::from))
        .rfind(|file| file.extension().is_some_and(|extension| extension == "wasm"))
        .ok_or_else(|| "cargo built no .wasm: is its [lib] a cdylib?".to_owned())
}
