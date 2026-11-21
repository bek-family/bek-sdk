//! An app's own files, which its package carries beside its code: its
//! markup and its style (`ui/`), its translations (`i18n/`, Fluent's
//! `.ftl`, a file a language). They travel in the component as a custom
//! section of their own, `bek-resources`, JSON (each file's path in the
//! app's folder and its text), before the publisher's signature, which
//! holds over them too. A file is text, at most 1 MiB, the whole of them
//! at most 8 MiB.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// The section's name.
pub const SECTION: &str = "bek-resources";
/// The folders of an app's folder whose files its package carries.
pub const FOLDERS: [&str; 2] = ["ui", "i18n"];
/// The most a file may be, and all of them together.
const MOST: usize = 1 << 20;
const MOST_ALL: usize = 8 << 20;

/// An app's files: each its path in the app's folder (`ui/main.html`) and
/// its text.
pub type Resources = BTreeMap<String, String>;

/// The files of `FOLDERS` in the app's folder `app`, as its package is to
/// carry them; none when it has none.
///
/// # Errors
///
/// When one cannot be read, is not text, or is too big.
pub fn in_folder(app: &Path) -> Result<Resources, String> {
    let mut files = Resources::new();
    for folder in FOLDERS {
        gather(app, Path::new(folder), &mut files)?;
    }
    let all: usize = files.values().map(String::len).sum();
    if all > MOST_ALL {
        return Err(format!("its files are {all} bytes, more than {MOST_ALL}"));
    }
    Ok(files)
}

/// The files under `app/under`, a folder below another, into `files`.
fn gather(app: &Path, under: &Path, files: &mut Resources) -> Result<(), String> {
    let Ok(entries) = fs::read_dir(app.join(under)) else {
        return Ok(());
    };
    let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = under.join(&name);
        if entry.path().is_dir() {
            gather(app, &path, files)?;
            continue;
        }
        let shown = path.to_string_lossy().replace('\\', "/");
        let text = fs::read_to_string(entry.path()).map_err(|error| format!("{shown}: {error}"))?;
        if text.len() > MOST {
            return Err(format!("{shown} is {} bytes, more than {MOST}", text.len()));
        }
        files.insert(shown, text);
    }
    Ok(())
}

/// `component` carrying `files` in its `bek-resources` section, in the
/// place of any it carried; to be signed after.
///
/// # Errors
///
/// When it is no WebAssembly binary, or is signed already.
pub fn with_resources(component: &[u8], files: &Resources) -> Result<Vec<u8>, String> {
    let sections = sections(component)?;
    if sections.iter().any(|section| section.name == Some("bek-signature")) {
        return Err("the component is signed already: its files go in before".to_owned());
    }
    let mut out = component[..8].to_vec();
    for section in sections.iter().filter(|section| section.name != Some(SECTION)) {
        out.extend_from_slice(&component[section.start..section.end]);
    }
    if !files.is_empty() {
        let json = serde_json::to_vec(files).map_err(|error| error.to_string())?;
        append_custom(&mut out, SECTION, &json);
    }
    Ok(out)
}

/// The files `component` carries; none when it carries none.
///
/// # Errors
///
/// When it is no WebAssembly binary, or its section cannot be read.
pub fn of_component(component: &[u8]) -> Result<Resources, String> {
    let sections = sections(component)?;
    let Some(section) = sections.iter().find(|section| section.name == Some(SECTION)) else {
        return Ok(Resources::new());
    };
    serde_json::from_slice(section.payload).map_err(|error| format!("its files: {error}"))
}

/// The path `path` names in an app's folder, when it names one there:
/// relative, below it, without `..`.
#[must_use]
pub fn within(path: &str) -> Option<&Path> {
    let named = Path::new(path);
    let plain = named.components().all(|part| matches!(part, std::path::Component::Normal(_)));
    (plain && !path.is_empty()).then_some(named)
}

/// A section of a WebAssembly binary: where it is, whole, its custom name
/// if it is a custom one, and what it holds past its name.
struct Section<'a> {
    start: usize,
    end: usize,
    name: Option<&'a str>,
    payload: &'a [u8],
}

/// The sections of a module or a component, after its 8-byte header.
fn sections(bytes: &[u8]) -> Result<Vec<Section<'_>>, String> {
    if bytes.len() < 8 || &bytes[..4] != b"\0asm" {
        return Err("not a WebAssembly binary".to_owned());
    }
    let mut found = Vec::new();
    let mut at = 8;
    while at < bytes.len() {
        let start = at;
        let id = bytes[at];
        let (size, read) = leb128(&bytes[at + 1..]).ok_or("a section's size")?;
        let body = at + 1 + read;
        let end = body.checked_add(size).filter(|end| *end <= bytes.len()).ok_or("cut short")?;
        let (name, payload) = if id == 0 {
            let (length, read) = leb128(&bytes[body..end]).ok_or("a custom section's name")?;
            let named = (body + read).checked_add(length).filter(|named| *named <= end);
            let named = named.ok_or("a custom section's name")?;
            let name = std::str::from_utf8(&bytes[body + read..named]).ok();
            (name, &bytes[named..end])
        } else {
            (None, &bytes[body..end])
        };
        found.push(Section { start, end, name, payload });
        at = end;
    }
    Ok(found)
}

/// An unsigned LEB128 number at the start of `bytes`, and how many bytes
/// it took.
fn leb128(bytes: &[u8]) -> Option<(usize, usize)> {
    let mut value: usize = 0;
    for (index, byte) in bytes.iter().enumerate().take(5) {
        value |= usize::from(byte & 0x7f) << (7 * index);
        if byte & 0x80 == 0 {
            return Some((value, index + 1));
        }
    }
    None
}

/// A custom section named `name` holding `data`, at the end of `out`.
fn append_custom(out: &mut Vec<u8>, name: &str, data: &[u8]) {
    let mut body = Vec::new();
    push_leb128(&mut body, name.len());
    body.extend_from_slice(name.as_bytes());
    body.extend_from_slice(data);
    out.push(0);
    push_leb128(out, body.len());
    out.extend_from_slice(&body);
}

fn push_leb128(out: &mut Vec<u8>, mut value: usize) {
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMPONENT: &[u8] = b"\0asm\x0d\0\x01\0";

    fn files() -> Resources {
        let mut files = Resources::new();
        files.insert("ui/main.html".to_owned(), "<x-page></x-page>".to_owned());
        files.insert("i18n/uz.ftl".to_owned(), "hello = Salom".to_owned());
        files
    }

    #[test]
    fn files_packed_are_read_back_and_replaced() {
        let packed = with_resources(COMPONENT, &files()).unwrap();
        assert_eq!(of_component(&packed).unwrap(), files());
        let mut fewer = files();
        fewer.remove("i18n/uz.ftl");
        let again = with_resources(&packed, &fewer).unwrap();
        assert_eq!(of_component(&again).unwrap(), fewer, "the section replaced, not added");
        assert!(of_component(COMPONENT).unwrap().is_empty());
    }

    #[test]
    fn files_go_in_before_the_signature_which_holds_over_them() {
        let manifest = crate::Manifest::named("notes", "1").packed();
        let packed = with_resources(COMPONENT, &files()).unwrap();
        let packed = bek_manifest::with_manifest(&packed, &manifest).unwrap();
        let key = bek_manifest::Key::from_bytes(&[3; 32]);
        let signed = bek_manifest::sign(&packed, &key).unwrap();
        assert_eq!(of_component(&signed).unwrap(), files());
        assert!(crate::Manifest::of_component(&signed).is_ok());
        assert!(with_resources(&signed, &files()).is_err(), "signed already");
    }

    #[test]
    fn a_folders_ui_and_translations_are_gathered() {
        let app = std::env::temp_dir().join(format!("bek-resources-{}", std::process::id()));
        let _ = fs::remove_dir_all(&app);
        fs::create_dir_all(app.join("ui/parts")).unwrap();
        fs::create_dir_all(app.join("i18n")).unwrap();
        fs::create_dir_all(app.join("src")).unwrap();
        fs::write(app.join("ui/main.html"), "<x-page/>").unwrap();
        fs::write(app.join("ui/parts/row.html"), "<x-row/>").unwrap();
        fs::write(app.join("i18n/en.ftl"), "hello = Hello").unwrap();
        fs::write(app.join("src/lib.rs"), "").unwrap();
        let gathered: Vec<String> = in_folder(&app).unwrap().into_keys().collect();
        assert_eq!(gathered, ["i18n/en.ftl", "ui/main.html", "ui/parts/row.html"]);
    }

    #[test]
    fn a_path_names_a_file_in_the_folder_only() {
        assert!(within("ui/main.html").is_some());
        assert!(within("../secret").is_none());
        assert!(within("/etc/passwd").is_none());
        assert!(within("ui/../../x").is_none());
        assert!(within("").is_none());
    }
}
