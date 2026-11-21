//! The app's words in the phone's language: its translations, Fluent's
//! `.ftl`, a file a language in its folder's `i18n/` (`en.ftl`, `uz.ftl`,
//! `ru.ftl`), which its package carries. A word its translation in the
//! phone's language lacks is English's; one English lacks too is its key,
//! for the developer to see. The phone's language is asked each time, so
//! that a change of it shows at the next view.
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

use std::cell::RefCell;

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource, FluentValue};

use crate::bek::host::{dom, host_api};

/// A value a word is given: a number, which Fluent's plurals choose by,
/// or a text.
#[derive(Clone, Debug, PartialEq)]
pub enum Arg {
    Number(f64),
    Text(String),
}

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

/// The translations read for a language: its own, then English's.
struct Loaded {
    language: String,
    bundles: Vec<FluentBundle<FluentResource>>,
}

thread_local! {
    static LOADED: RefCell<Option<Loaded>> = const { RefCell::new(None) };
}

/// The word `key` in the phone's language.
#[must_use]
pub fn t(key: &str) -> String {
    t_with(key, &[])
}

/// The word `key` in the phone's language, given `args`.
#[must_use]
pub fn t_with(key: &str, args: &[(&str, Arg)]) -> String {
    let language = language();
    LOADED.with_borrow_mut(|loaded| {
        if loaded.as_ref().is_none_or(|loaded| loaded.language != language) {
            *loaded = Some(load(&language));
        }
        let bundles = loaded.as_ref().map_or(&[][..], |loaded| loaded.bundles.as_slice());
        word(bundles, key, args).unwrap_or_else(|| key.to_owned())
    })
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

/// The translations of `language`, then English's.
fn load(language: &str) -> Loaded {
    let mut bundles = Vec::new();
    for named in [language, "en"] {
        if bundles.len() == 1 && named == language {
            continue;
        }
        if let Some(bundle) = bundle(named) {
            bundles.push(bundle);
        }
    }
    Loaded { language: language.to_owned(), bundles }
}

/// The bundle of `i18n/<language>.ftl`, if the app has it; what of it
/// cannot be read is left out, the rest kept.
fn bundle(language: &str) -> Option<FluentBundle<FluentResource>> {
    let text = crate::resource(&format!("i18n/{language}.ftl"))?;
    let resource = FluentResource::try_new(text).unwrap_or_else(|(partly, _)| partly);
    let tag = language.parse().ok()?;
    let mut bundle = FluentBundle::new(vec![tag]);
    // On a phone's screen, not in a paragraph of another direction:
    // no isolating marks around what is put in.
    bundle.set_use_isolating(false);
    bundle.add_resource(resource).ok()?;
    Some(bundle)
}

/// `key` given `args`, from the first of `bundles` that has it.
fn word(
    bundles: &[FluentBundle<FluentResource>],
    key: &str,
    args: &[(&str, Arg)],
) -> Option<String> {
    let mut fluent = FluentArgs::new();
    for (name, arg) in args {
        let value = match arg {
            Arg::Number(number) => FluentValue::from(*number),
            Arg::Text(text) => FluentValue::from(text.clone()),
        };
        fluent.set(*name, value);
    }
    bundles.iter().find_map(|bundle| {
        let pattern = bundle.get_message(key)?.value()?;
        let mut errors = Vec::new();
        Some(bundle.format_pattern(pattern, Some(&fluent), &mut errors).into_owned())
    })
}
