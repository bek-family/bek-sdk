//! Apps in C: the phone's world as C, wit-bindgen's (`phone_app.h`,
//! `phone_app.c`, and the world's type as an object to link), made from
//! the world `bek-app` carries, at each build, into `target/bek/c`; the
//! app's `src/*.c` compiled with them by wasi-sdk's clang for
//! `wasm32-wasip2`, whose linker makes the component. wasi-sdk is the one
//! `WASI_SDK_PATH` names.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use wit_bindgen_core::Files;
use wit_parser::Resolve;

/// The phone's world, as `bek-app` was built with it.
const PHONE_WIT: &str = include_str!("../../../wit/phone.wit");
const HOST_WIT: &str = include_str!("../../../wit/deps/bek-host/world.wit");
/// The variable that names wasi-sdk's folder.
const SDK_VARIABLE: &str = "WASI_SDK_PATH";

/// Where the template's files go in a C app's folder, and what each holds.
pub const TEMPLATE: &[(&str, &str)] = &[
    (".gitignore", include_str!("../templates/c/gitignore")),
    (".clang-format", include_str!("../templates/c/clang-format")),
    ("manifest.toml", include_str!("../templates/c/manifest.toml")),
    ("README.md", include_str!("../templates/c/README.md")),
    ("src/app.c", include_str!("../templates/c/src/app.c")),
    ("ui/main.html", include_str!("../templates/c/ui/main.html")),
    ("ui/style.css", include_str!("../templates/c/ui/style.css")),
    ("i18n/en.ftl", include_str!("../templates/c/i18n/en.ftl")),
    ("i18n/uz.ftl", include_str!("../templates/c/i18n/uz.ftl")),
    ("i18n/ru.ftl", include_str!("../templates/c/i18n/ru.ftl")),
    ("tests/start.toml", include_str!("../templates/c/tests/start.toml")),
];

/// The C app in `folder`, named `name`, built; its component.
///
/// # Errors
///
/// When wasi-sdk is not found, the bindings cannot be made, or the code
/// does not compile.
pub fn build(folder: &Path, name: &str) -> Result<PathBuf, String> {
    let sdk = std::env::var_os(SDK_VARIABLE)
        .map(PathBuf::from)
        .filter(|sdk| sdk.join("bin/clang").exists())
        .ok_or_else(|| format!("{SDK_VARIABLE} names no wasi-sdk (wasi-sdk 34 or later)"))?;
    let out = folder.join("target/bek/c");
    fs::create_dir_all(&out).map_err(|error| format!("{}: {error}", out.display()))?;
    bindings(&out)?;
    let mut sources: Vec<PathBuf> = fs::read_dir(folder.join("src"))
        .map_err(|error| error.to_string())?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|extension| extension == "c"))
        .collect();
    sources.sort();
    let component = out.join(format!("{name}.wasm"));
    let status = Command::new(sdk.join("bin/clang"))
        .args(["--target=wasm32-wasip2", "-O2", "-std=c11", "-Wall", "-Wextra", "-Werror"])
        .args(["-mexec-model=reactor", "-I"])
        .arg(&out)
        .args(&sources)
        .arg(out.join("phone_app.c"))
        .arg(out.join("phone_app_component_type.o"))
        .arg("-o")
        .arg(&component)
        .status()
        .map_err(|error| format!("clang: {error}"))?;
    if !status.success() {
        return Err("it did not build".to_owned());
    }
    Ok(component)
}

/// The world's C bindings written into `out`.
fn bindings(out: &Path) -> Result<(), String> {
    let mut resolve = Resolve::default();
    resolve
        .push_source("wit/deps/bek-host/world.wit", HOST_WIT)
        .map_err(|error| format!("bek-host's world: {error}"))?;
    let phone = resolve
        .push_source("wit/phone.wit", PHONE_WIT)
        .map_err(|error| format!("the phone's world: {error}"))?;
    let world =
        resolve.select_world(&[phone], Some("phone-app")).map_err(|error| error.to_string())?;
    let mut files = Files::default();
    let options = wit_bindgen_c::Opts::default();
    options
        .build()
        .generate(&mut resolve, world, &mut files)
        .map_err(|error| format!("the bindings: {error}"))?;
    for (name, contents) in files.iter() {
        let path = out.join(name);
        let same = fs::read(&path).is_ok_and(|old| old == contents);
        if !same {
            fs::write(&path, contents).map_err(|error| format!("{}: {error}", path.display()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_worlds_c_bindings_are_made() {
        let out = std::env::temp_dir().join(format!("bek-app-c-{}", std::process::id()));
        fs::create_dir_all(&out).unwrap();
        bindings(&out).unwrap();
        let header = fs::read_to_string(out.join("phone_app.h")).unwrap();
        assert!(header.contains("bek_host_dom_set_markup"), "the host's DOM");
        assert!(header.contains("bek_phone_words_word"), "the phone's words");
        assert!(out.join("phone_app_component_type.o").exists());
    }
}
