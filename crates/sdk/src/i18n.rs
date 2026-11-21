//! The app's words in the phone's language: its translations, Fluent's
//! `.ftl`, a file a language in its folder's `i18n/` (`en.ftl`, `uz.ftl`,
//! `ru.ftl`), which its package carries and the phone reads for it (the
//! world's `words`). A word its translation in the phone's language lacks
//! is English's; one English lacks too is its key, for the developer to
//! see.
//!
//! ```ftl
//! notes-title = Notes
//! notes-count = { $count ->
//!     [one] One note
//!    *[other] { $count } notes
//! }
//! ```
//!
//! ```ignore
//! let title = bek_sdk::i18n::t("notes-title");
//! let count = bek_sdk::i18n::t_with("notes-count", &[("count", notes.len().into())]);
//! ```
//!
//! A page's markup says its words by key, `<h1 data-t="notes-title"></h1>`
//! (and a field's placeholder by `data-t-placeholder`), and [`translate`]
//! puts them in.

use crate::bek::host::{dom, host_api};
pub use crate::bek::phone::words::Arg;

macro_rules! numbers {
    ($($kind:ty),*) => {
        $(impl From<$kind> for Arg {
            fn from(number: $kind) -> Self {
                Self::Number(f64::from(number))
            }
        })*
    };
}

numbers!(i32, u32, f32, f64);

macro_rules! counts {
    ($($kind:ty),*) => {
        $(impl From<$kind> for Arg {
            // A count past 2^53, where f64 loses whole numbers, has no
            // word of its own.
            #[allow(clippy::cast_precision_loss)]
            fn from(count: $kind) -> Self {
                Self::Number(count as f64)
            }
        })*
    };
}

counts!(i64, u64, usize);

impl From<&str> for Arg {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

impl From<String> for Arg {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

/// The word `key` in the phone's language.
#[must_use]
pub fn t(key: &str) -> String {
    t_with(key, &[])
}

/// The word `key` in the phone's language, given `args`.
#[must_use]
pub fn t_with(key: &str, args: &[(&str, Arg)]) -> String {
    let args: Vec<(String, Arg)> =
        args.iter().map(|(name, arg)| ((*name).to_owned(), arg.clone())).collect();
    crate::bek::phone::words::word(key, &args)
}

/// Every element under `scope` that names a word by `data-t` given it as
/// its text, and each that names one by `data-t-placeholder` given it as
/// its placeholder.
pub fn translate(scope: dom::Node) {
    for element in dom::query_all(scope, "[data-t]") {
        if let Some(key) = dom::get_attribute(element, "data-t") {
            dom::set_text(element, &t(&key));
        }
    }
    for element in dom::query_all(scope, "[data-t-placeholder]") {
        if let Some(key) = dom::get_attribute(element, "data-t-placeholder") {
            dom::set_attribute(element, "placeholder", &t(&key));
        }
    }
}

/// The phone's language: `uz` of `uz-UZ`.
#[must_use]
pub fn language() -> String {
    let locale = host_api::locale();
    locale.split(['-', '_']).next().unwrap_or("en").to_owned()
}
