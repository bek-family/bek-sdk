//! The rules every Bek OS app keeps (Bek OS's plan, "Ilova UI madaniyati"):
//!
//! - its manifest is right;
//! - a line is at most 100 characters, in its code, its look and its
//!   translations;
//! - its code holds no markup or style, which are its `ui/` files';
//! - its words are in its translations only, and English, Uzbek and
//!   Russian have every one, each word its code or its markup names among
//!   them;
//! - its look takes colors from the system's tokens only (`var(--bek-…)`),
//!   or from a palette of its own: one file, `ui/palette.css`, which holds
//!   nothing but colors by names of the app's (`--chat-bubble: #effdde;`),
//!   and which its `ui/style.css` imports, as it may others;
//! - it has a headless test (`tests/*.toml`);
//! - Rust's code is as rustfmt has it, and clippy (pedantic, functions of
//!   at most 40 lines, as its template says) finds nothing; C's is as
//!   clang-format has it (its `.clang-format`), when there is clang-format;
//!   Python's strings are read as Python writes them (`#` comments, its
//!   quotes, docstrings passed over); C#'s as C's are, its words named by
//!   `T("key")` as well as `t("key")`.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::build::{self, Language};

/// The longest a line may be, in characters.
const LONGEST: usize = 100;
/// The one file of an app that may say what its own colors are.
const PALETTE: &str = "ui/palette.css";
/// The phone's languages, each a translation an app has.
const LANGUAGES: [&str; 3] = ["en", "uz", "ru"];
/// Words of CSS that name a color without a token.
const COLOR_NAMES: [&str; 12] = [
    "white", "black", "red", "green", "blue", "gray", "grey", "yellow", "orange", "purple", "pink",
    "brown",
];
/// CSS properties a string of code would hold if it held style.
const PROPERTIES: [&str; 10] = [
    "color:",
    "background:",
    "margin:",
    "padding:",
    "font-size:",
    "display:",
    "border:",
    "width:",
    "height:",
    "flex:",
];

/// What the app in `folder` breaks of the rules, a line each, as
/// `file:line: what`; none when it keeps them all.
///
/// # Errors
///
/// When its folder cannot be read.
pub fn lint(folder: &Path) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    if let Err(error) = build::manifest(folder) {
        found.push(error);
    }
    let code = files(folder, "src", &["rs", "c", "h", "py", "cs"]);
    let looks = files(folder, "ui", &["css"]);
    let markup = files(folder, "ui", &["html"]);
    let words = files(folder, "i18n", &["ftl"]);
    for file in code.iter().chain(&looks).chain(&markup).chain(&words) {
        long_lines(folder, file, &mut found);
    }
    for file in &code {
        markup_in_code(folder, file, &mut found);
    }
    for file in &looks {
        if shown(folder, file) == PALETTE {
            only_names(file, &mut found);
        } else {
            raw_colors(folder, file, &mut found);
        }
        imports(folder, file, &mut found);
    }
    translations(folder, (&code, &markup), &mut found);
    if files(folder, "tests", &["toml"]).is_empty() {
        found.push("tests/: no headless test (tests/<name>.toml)".to_owned());
    }
    match build::language(folder) {
        Ok(Language::Rust) => rust_tools(folder, &mut found),
        Ok(Language::C) => clang_format(folder, &code, &mut found),
        Ok(Language::Python | Language::CSharp) | Err(_) => {}
    }
    Ok(found)
}

/// The files under `folder/under` with one of `extensions`, sorted.
fn files(folder: &Path, under: &str, extensions: &[&str]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![folder.join(under)];
    while let Some(next) = folders.pop() {
        for entry in fs::read_dir(&next).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else if path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| extensions.contains(&e))
            {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// `file` as the app's folder names it.
fn shown(folder: &Path, file: &Path) -> String {
    file.strip_prefix(folder).unwrap_or(file).to_string_lossy().replace('\\', "/")
}

fn long_lines(folder: &Path, file: &Path, found: &mut Vec<String>) {
    let text = fs::read_to_string(file).unwrap_or_default();
    for (number, line) in text.lines().enumerate() {
        let length = line.chars().count();
        if length > LONGEST {
            let name = shown(folder, file);
            found.push(format!("{name}:{}: {length} characters, more than {LONGEST}", number + 1));
        }
    }
}

/// Each string of `file`'s code that holds markup or style.
fn markup_in_code(folder: &Path, file: &Path, found: &mut Vec<String>) {
    let text = fs::read_to_string(file).unwrap_or_default();
    let python = file.extension().is_some_and(|extension| extension == "py");
    let strings = if python { python_literals(&text) } else { literals(&text) };
    for (line, literal) in strings {
        let markup = has_tag(&literal);
        // A rule's braces, a declaration's colon and its semicolon: a
        // format string's `{h:02}` has no semicolon.
        let rule = ['{', '}', ':', ';'].iter().all(|mark| literal.contains(*mark));
        let style = PROPERTIES.iter().any(|property| literal.contains(property)) || rule;
        if markup || style {
            let what = if markup { "markup" } else { "style" };
            let name = shown(folder, file);
            found.push(format!("{name}:{line}: {what} in code: it belongs in ui/"));
        }
    }
}

/// Whether `text` holds an HTML tag: `<` and a letter or `/`, and a `>`.
fn has_tag(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.windows(2).enumerate().any(|(at, pair)| {
        pair[0] == b'<'
            && (pair[1].is_ascii_alphabetic() || pair[1] == b'/')
            && text[at..].contains('>')
    })
}

/// The string literals of C or Rust code, each with the line it begins
/// on; comments passed over.
fn literals(code: &str) -> Vec<(usize, String)> {
    let mut scan = Scan { chars: code.chars().peekable(), line: 1 };
    let mut found = Vec::new();
    while let Some(character) = scan.chars.next() {
        match character {
            '\n' => scan.line += 1,
            '/' if scan.chars.peek() == Some(&'/') => scan.past("\n"),
            '/' if scan.chars.peek() == Some(&'*') => scan.past("*/"),
            '\'' => scan.character(),
            '"' => {
                let begun = scan.line;
                found.push((begun, scan.string()));
            }
            _ => {}
        }
    }
    found
}

/// The string literals of Python code, each with the line it begins on;
/// comments and docstrings (triple-quoted) passed over.
fn python_literals(code: &str) -> Vec<(usize, String)> {
    let mut scan = Scan { chars: code.chars().peekable(), line: 1 };
    let mut found = Vec::new();
    while let Some(character) = scan.chars.next() {
        match character {
            '\n' => scan.line += 1,
            '#' => scan.past("\n"),
            '"' | '\'' => {
                let begun = scan.line;
                if let Some(literal) = scan.python_string(character) {
                    found.push((begun, literal));
                }
            }
            _ => {}
        }
    }
    found
}

/// Code read a character at a time, and the line it is at.
struct Scan<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
    line: usize,
}

impl Scan<'_> {
    fn next(&mut self) -> Option<char> {
        let next = self.chars.next();
        self.line += usize::from(next == Some('\n'));
        next
    }

    /// The rest of a Python string begun by `quote`: its text, or `None`
    /// for a triple-quoted one (a docstring), passed over.
    fn python_string(&mut self, quote: char) -> Option<String> {
        if self.chars.peek() == Some(&quote) {
            self.chars.next();
            if self.chars.peek() != Some(&quote) {
                return Some(String::new());
            }
            self.chars.next();
            let mut run = 0;
            while let Some(next) = self.next() {
                run = if next == quote { run + 1 } else { 0 };
                if run == 3 {
                    break;
                }
            }
            return None;
        }
        let mut text = String::new();
        while let Some(next) = self.next() {
            match next {
                '\\' => {
                    if let Some(escaped) = self.next() {
                        text.push(escaped);
                    }
                }
                '\n' => break,
                _ if next == quote => break,
                _ => text.push(next),
            }
        }
        Some(text)
    }

    /// Past the next `end`: a comment's.
    fn past(&mut self, end: &str) {
        let mut last = ' ';
        while let Some(next) = self.next() {
            if end.len() == 1 && next == '\n' || end.len() == 2 && last == '*' && next == '/' {
                return;
            }
            last = next;
        }
    }

    /// Past a character, 'x' or '\n'; or a lifetime, which has no end.
    fn character(&mut self) {
        let mut taken = 0;
        while let Some(&next) = self.chars.peek() {
            if next == '\'' || next == '\n' || taken > 4 {
                break;
            }
            taken += 1;
            self.chars.next();
        }
        if self.chars.peek() == Some(&'\'') {
            self.chars.next();
        }
    }

    /// The rest of a string, its escapes left out; past its end.
    fn string(&mut self) -> String {
        let mut literal = String::new();
        while let Some(next) = self.next() {
            match next {
                '\\' => _ = self.next(),
                '"' => break,
                other => literal.push(other),
            }
        }
        literal
    }
}

/// Each color of `file`'s CSS that is not a token's.
fn raw_colors(folder: &Path, file: &Path, found: &mut Vec<String>) {
    let text = without_comments(&fs::read_to_string(file).unwrap_or_default());
    for (number, line) in text.lines().enumerate() {
        if let Some(color) = raw_color(line) {
            let name = shown(folder, file);
            found.push(format!("{name}:{}: {color}: a color comes from var(--bek-…)", number + 1));
        }
    }
}

/// Each declaration of the palette `file` that is not a color of the app's
/// own by its name.
fn only_names(file: &Path, found: &mut Vec<String>) {
    let text = without_comments(&fs::read_to_string(file).unwrap_or_default());
    let mut line = 1;
    for piece in text.split_inclusive(['{', '}', ';']) {
        let said = piece.trim_end_matches(['{', '}', ';']).trim();
        let blank = &piece[..piece.len() - piece.trim_start().len()];
        let begins = line + blank.matches('\n').count();
        line += piece.matches('\n').count();
        let own = said.starts_with("--") && !said.starts_with("--bek-");
        if !said.is_empty() && !piece.ends_with('{') && !own {
            let name = said.split_once(':').map_or(said, |(name, _)| name.trim());
            let what = "a palette holds colors by the app's own names only (--name: #…)";
            found.push(format!("{PALETTE}:{begins}: {name}: {what}"));
        }
    }
}

/// Each file the stylesheet `file` imports that is not there.
fn imports(folder: &Path, file: &Path, found: &mut Vec<String>) {
    let text = without_comments(&fs::read_to_string(file).unwrap_or_default());
    for import in text.split("@import").skip(1) {
        let name = import.split(';').next().unwrap_or_default().trim().trim_matches(['"', '\'']);
        if !file.with_file_name(name).is_file() {
            found.push(format!("{}: imports {name}, which is not there", shown(folder, file)));
        }
    }
}

/// CSS with its comments blanked, its lines where they were.
fn without_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(at) = rest.find("/*") {
        out.push_str(&rest[..at]);
        let end = rest[at..].find("*/").map_or(rest.len(), |end| at + end + 2);
        out.extend(rest[at..end].chars().filter(|character| *character == '\n'));
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// A color in `css` not taken from a token: `#hex`, `rgb(`, `hsl(`, or a
/// color's name as a value.
fn raw_color(css: &str) -> Option<String> {
    let lower = css.to_ascii_lowercase();
    if let Some(at) = lower.find('#') {
        let digits: String = lower[at + 1..].chars().take_while(char::is_ascii_hexdigit).collect();
        if [3, 4, 6, 8].contains(&digits.len()) && lower.contains(':') {
            return Some(format!("#{digits}"));
        }
    }
    for function in ["rgb(", "rgba(", "hsl(", "hsla("] {
        if lower.contains(function) {
            return Some(function.trim_end_matches('(').to_owned());
        }
    }
    let value = lower.split_once(':')?.1;
    let words = value.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'));
    words.into_iter().find(|word| COLOR_NAMES.contains(word)).map(str::to_owned)
}

/// The translations: one a language, each with every word English has and
/// none it has not, and English with every word the code and the markup
/// name.
fn translations(folder: &Path, (code, markup): (&[PathBuf], &[PathBuf]), found: &mut Vec<String>) {
    let keys_of = |language: &str| {
        let text = fs::read_to_string(folder.join(format!("i18n/{language}.ftl"))).ok()?;
        Some(ftl_keys(&text))
    };
    let Some(english) = keys_of("en") else {
        found.push("i18n/en.ftl: no English translation".to_owned());
        return;
    };
    for language in &LANGUAGES[1..] {
        let Some(keys) = keys_of(language) else {
            found.push(format!("i18n/{language}.ftl: no translation"));
            continue;
        };
        for missing in english.difference(&keys) {
            found.push(format!("i18n/{language}.ftl: no {missing}, which en.ftl has"));
        }
        for extra in keys.difference(&english) {
            found.push(format!("i18n/{language}.ftl: {extra}, which en.ftl has not"));
        }
    }
    for (file, key) in named_keys(code, markup) {
        if !english.contains(&key) {
            found.push(format!(
                "{}: names the word {key}, which en.ftl has not",
                shown(folder, &file)
            ));
        }
    }
}

/// The words a `.ftl` defines: its messages' names (terms, `-x`, are its
/// own).
fn ftl_keys(text: &str) -> BTreeSet<String> {
    text.lines()
        .filter(|line| line.starts_with(|c: char| c.is_ascii_alphabetic()))
        .filter_map(|line| line.split_once('='))
        .map(|(key, _)| key.trim().to_owned())
        .collect()
}

/// The words code names (`t("key")`, `t_with("key"`) and markup names
/// (`data-t="key"`, `data-t-placeholder="key"`), each with its file.
fn named_keys(code: &[PathBuf], markup: &[PathBuf]) -> Vec<(PathBuf, String)> {
    let mut named = Vec::new();
    let mut after = |file: &PathBuf, marks: &[&str], end: char| {
        let text = fs::read_to_string(file).unwrap_or_default();
        for mark in marks {
            for (at, _) in text.match_indices(mark) {
                // `t("` of `t("key")`, not of `print("` or `tint("`.
                let before = text[..at].chars().next_back();
                if before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '-') {
                    continue;
                }
                let rest = &text[at + mark.len()..];
                if let Some(key) = rest.split(end).next().filter(|key| !key.is_empty()) {
                    named.push((file.clone(), key.to_owned()));
                }
            }
        }
    };
    for file in code {
        after(file, &["t(\"", "t_with(\"", "T(\""], '"');
    }
    for file in markup {
        after(file, &["data-t=\"", "data-t-placeholder=\""], '"');
    }
    named
}

/// clang-format on a C app's code, if this computer has it: what it finds.
fn clang_format(folder: &Path, code: &[PathBuf], found: &mut Vec<String>) {
    let output = Command::new("clang-format")
        .current_dir(folder)
        .args(["--dry-run", "--Werror"])
        .args(code)
        .output();
    if let Ok(output) = output
        && !output.status.success()
    {
        let said = String::from_utf8_lossy(&output.stderr);
        let first = said.lines().find(|line| !line.trim().is_empty()).unwrap_or_default();
        found.push(format!("clang-format: {first}"));
    }
}

/// rustfmt and clippy on a Rust app: what they find.
fn rust_tools(folder: &Path, found: &mut Vec<String>) {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let steps: [&[&str]; 2] = [
        &["fmt", "--check"],
        &["clippy", "--quiet", "--release", "--target", "wasm32-wasip2", "--", "-D", "warnings"],
    ];
    for step in steps {
        let output = Command::new(&cargo).current_dir(folder).args(step).output();
        match output {
            Ok(output) if output.status.success() => {}
            Ok(output) => {
                let said = String::from_utf8_lossy(&output.stderr).into_owned()
                    + &String::from_utf8_lossy(&output.stdout);
                let first = said.lines().find(|line| !line.trim().is_empty()).unwrap_or_default();
                found.push(format!("cargo {}: {first}", step[0]));
            }
            Err(error) => found.push(format!("cargo {}: {error}", step[0])),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_of_code_are_found_but_not_in_comments() {
        let code = "// \"<p>no</p>\"\nlet a = \"<x-row>\";\n/* \"color: red;\" */\nlet b = 'x';\n";
        let found = literals(code);
        assert_eq!(found, [(2, "<x-row>".to_owned())]);
        assert!(has_tag("<x-row>") && has_tag("</p>") && !has_tag("a < b") && !has_tag("1<2"));
    }

    #[test]
    fn pythons_strings_are_found_but_not_in_comments_or_docstrings() {
        let code = "\"\"\"A <b>doc</b>, \"quoted\".\"\"\"\n# '<p>no</p>'\na = '<x-row>'\nb = \"it's\"\nc = ''\n";
        let found = python_literals(code);
        let expected = [(3, "<x-row>".to_owned()), (4, "it's".to_owned()), (5, String::new())];
        assert_eq!(found, expected);
    }

    #[test]
    fn a_comment_of_css_is_no_color() {
        let css = "/* white\n */ a { color: var(--bek-ink); }\n/* #fff */";
        assert_eq!(without_comments(css), "\n a { color: var(--bek-ink); }\n");
    }

    #[test]
    fn a_format_string_is_no_style_and_tint_is_no_word() {
        let folder = std::env::temp_dir().join(format!("bek-lint-{}", std::process::id()));
        fs::create_dir_all(folder.join("src")).unwrap();
        let code =
            "let a = format!(\"{h:02}:{m:02}\");\nlet b = tint(\"x\");\nlet c = t(\"hi\");\n";
        fs::write(folder.join("src/lib.rs"), code).unwrap();
        let mut found = Vec::new();
        markup_in_code(&folder, &folder.join("src/lib.rs"), &mut found);
        assert_eq!(found, Vec::<String>::new());
        let named = named_keys(&[folder.join("src/lib.rs")], &[]);
        let keys: Vec<&str> = named.iter().map(|(_, key)| key.as_str()).collect();
        assert_eq!(keys, ["hi"]);
    }

    #[test]
    fn a_color_not_from_a_token_is_found() {
        assert_eq!(raw_color("color: #6750a4;").as_deref(), Some("#6750a4"));
        assert_eq!(raw_color("background: rgb(1, 2, 3);").as_deref(), Some("rgb"));
        assert_eq!(raw_color("border: 1px solid white;").as_deref(), Some("white"));
        assert_eq!(raw_color("color: var(--bek-color-ink);"), None);
        assert_eq!(raw_color("#main {"), None, "an id is no color");
    }

    #[test]
    fn a_palette_holds_an_apps_own_colors_and_nothing_else() {
        let folder = std::env::temp_dir().join(format!("bek-palette-{}", std::process::id()));
        fs::create_dir_all(folder.join("ui")).unwrap();
        let file = folder.join(PALETTE);
        let palette = "/* Its own. */\n:root {\n  --chat-out: #effdde; --chat-in: white;\n}\n\n\
                       @media (prefers-color-scheme: dark) {\n  :root { --chat-out: #223; }\n}\n";
        fs::write(&file, palette).unwrap();
        let mut found = Vec::new();
        only_names(&file, &mut found);
        assert_eq!(found, Vec::<String>::new());
        fs::write(&file, ":root {\n  color: red;\n  --bek-card: #fff;\n}\n").unwrap();
        only_names(&file, &mut found);
        assert_eq!(found.len(), 2);
        assert!(found[0].starts_with("ui/palette.css:2: color:"), "{found:?}");
        assert!(found[1].starts_with("ui/palette.css:3: --bek-card:"), "{found:?}");
        found.clear();
        let style = folder.join("ui/style.css");
        fs::write(&style, "@import \"palette.css\";\n@import \"chat.css\";\n").unwrap();
        imports(&folder, &style, &mut found);
        assert_eq!(found, ["ui/style.css: imports chat.css, which is not there"]);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_translations_words_are_its_messages() {
        let ftl =
            "# a comment\nhello = Hello\n-brand = Bek\ncount = { $n ->\n   *[other] { $n }\n}\n";
        let keys: Vec<String> = ftl_keys(ftl).into_iter().collect();
        assert_eq!(keys, ["count", "hello"]);
    }
}
