//! Apps in C#: a project (`<name>.csproj`) that componentize-dotnet's SDK
//! builds, ahead of time by NativeAOT-LLVM, into a component of the
//! phone's world, which `bek-app` writes into `target/bek/cs/wit` at each
//! build: its project names it there (`<Wit Include="target/bek/cs/wit"
//! World="phone-app" />`). Its code (`src/*.cs`) implements
//! `PhoneAppWorldExportsImpl` (`Init`, `Update`) and calls the world from
//! `PhoneAppWorld.wit.Imports`. The .NET SDK (10 or later) is the one the
//! build is given (`DOTNET`, else the one on the path).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The phone's world, as `bek-app` was built with it.
const PHONE_WIT: &str = include_str!("../../apphost/wit/phone.wit");
const HOST_WIT: &str = include_str!("../../apphost/wit/deps/bek-host/world.wit");

/// Where a C# app's project finds the world.
pub const WIT: &str = "target/bek/cs/wit";

/// The .NET SDK as this computer's environment names it: `DOTNET`, else
/// the first `dotnet` on the path.
#[must_use]
pub fn from_env() -> Option<PathBuf> {
    if let Some(named) = std::env::var_os("DOTNET") {
        return Some(PathBuf::from(named));
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|folder| folder.join("dotnet"))
        .find(|candidate| candidate.is_file())
}

/// The project in `folder`, if there is one: a `.csproj` of its own.
#[must_use]
pub fn project(folder: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(folder).ok()?;
    entries
        .flatten()
        .map(|entry| entry.path())
        .find(|path| path.extension().is_some_and(|extension| extension == "csproj"))
}

/// The C# app in `folder` built by the .NET SDK `dotnet`; its component.
///
/// # Errors
///
/// When there is no .NET SDK, or the app does not build.
pub fn build(folder: &Path, dotnet: Option<&Path>) -> Result<PathBuf, String> {
    let dotnet = dotnet.ok_or("no .NET SDK: DOTNET names its dotnet, or put it on the path")?;
    let project = project(folder).ok_or("no .csproj")?;
    write_world(&folder.join(WIT))?;
    let status = Command::new(dotnet)
        .current_dir(folder)
        .args(["build", "-c", "Release", "-v", "quiet", "-nologo"])
        .arg(&project)
        .status()
        .map_err(|error| format!("{}: {error}", dotnet.display()))?;
    if !status.success() {
        return Err("it did not build".to_owned());
    }
    published(folder).ok_or_else(|| "the build made no .wasm in bin/Release".to_owned())
}

/// The component the build published: the newest `.wasm` of
/// `bin/Release/<framework>/wasi-wasm/publish`.
fn published(folder: &Path) -> Option<PathBuf> {
    let frameworks = fs::read_dir(folder.join("bin/Release")).ok()?;
    frameworks
        .flatten()
        .filter_map(|framework| fs::read_dir(framework.path().join("wasi-wasm/publish")).ok())
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "wasm"))
        .max_by_key(|path| fs::metadata(path).and_then(|meta| meta.modified()).ok())
}

/// The phone's world written into `wit`: its own file, and bek-host's
/// under `deps/`.
fn write_world(wit: &Path) -> Result<(), String> {
    let host = wit.join("deps/bek-host");
    fs::create_dir_all(&host).map_err(|error| format!("{}: {error}", host.display()))?;
    for (path, text) in [(wit.join("phone.wit"), PHONE_WIT), (host.join("world.wit"), HOST_WIT)] {
        if fs::read_to_string(&path).is_ok_and(|old| old == text) {
            continue;
        }
        fs::write(&path, text).map_err(|error| format!("{}: {error}", path.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_is_found_and_the_world_written_beside_it() {
        let folder = std::env::temp_dir().join(format!("bek-app-cs-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("todo.csproj"), "<Project />").unwrap();
        assert_eq!(project(&folder), Some(folder.join("todo.csproj")));
        write_world(&folder.join(WIT)).unwrap();
        let phone = fs::read_to_string(folder.join(WIT).join("phone.wit")).unwrap();
        assert!(phone.contains("world phone-app"));
        assert!(published(&folder).is_none(), "nothing built yet");
        let _ = fs::remove_dir_all(&folder);
    }

    #[test]
    fn without_the_dotnet_sdk_it_says_so() {
        let error = build(Path::new("."), None).unwrap_err();
        assert!(error.contains(".NET SDK"), "{error}");
    }
}
