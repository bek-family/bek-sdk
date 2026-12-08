//! Apps in Python: `src/app.py` (and the modules it imports from `src/`)
//! made a component of the phone's world by componentize-py, which
//! carries `CPython` in it, from the world `bek-app` carries, written at each
//! build into `target/bek/py/wit`. The app's class is `WitWorld`, as
//! componentize-py's bindings name the world's exports; it imports the
//! world's interfaces from `wit_world.imports`. componentize-py is the one
//! the build is given (`COMPONENTIZE_PY`, else the one on the path).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The phone's world, as `bek-app` was built with it.
const PHONE_WIT: &str = include_str!("../../apphost/wit/phone.wit");
const HOST_WIT: &str = include_str!("../../apphost/wit/deps/bek-host/world.wit");

/// The module componentize-py starts from, in `src/`.
pub const MODULE: &str = "app";

/// componentize-py as this computer's environment names it:
/// `COMPONENTIZE_PY`, else the first on the path.
#[must_use]
pub fn from_env() -> Option<PathBuf> {
    if let Some(named) = std::env::var_os("COMPONENTIZE_PY") {
        return Some(PathBuf::from(named));
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|folder| folder.join("componentize-py"))
        .find(|candidate| candidate.is_file())
}

/// The Python app in `folder`, named `name`, made a component by
/// `componentize`; its component.
///
/// # Errors
///
/// When there is no componentize-py, or the app does not build.
pub fn build(folder: &Path, name: &str, componentize: Option<&Path>) -> Result<PathBuf, String> {
    let componentize = componentize
        .ok_or("no componentize-py: COMPONENTIZE_PY names it, or put it on the path")?;
    let out = folder.join("target/bek/py");
    let wit = out.join("wit");
    write_world(&wit)?;
    let component = out.join(format!("{name}.wasm"));
    let status = Command::new(componentize)
        .arg("-d")
        .arg(&wit)
        .args(["-w", "phone-app", "componentize", MODULE, "-p"])
        .arg(folder.join("src"))
        .arg("-o")
        .arg(&component)
        .status()
        .map_err(|error| format!("{}: {error}", componentize.display()))?;
    if !status.success() {
        return Err("it did not build".to_owned());
    }
    Ok(component)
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
    fn the_world_is_written_for_componentize_py() {
        let wit = std::env::temp_dir().join(format!("bek-app-py-{}", std::process::id()));
        write_world(&wit).unwrap();
        let phone = fs::read_to_string(wit.join("phone.wit")).unwrap();
        assert!(phone.contains("world phone-app"));
        assert!(fs::read_to_string(wit.join("deps/bek-host/world.wit")).unwrap().contains("dom"));
        let _ = fs::remove_dir_all(&wit);
    }

    #[test]
    fn without_componentize_py_it_says_so() {
        let error = build(Path::new("."), "todo", None).unwrap_err();
        assert!(error.contains("componentize-py"), "{error}");
    }
}
