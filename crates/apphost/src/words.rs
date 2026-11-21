//! The app's words (`words`), in the phone's language: its translations,
//! Fluent's `.ftl` (`i18n/<language>.ftl` of its own files), read when a
//! word is first asked in a language, and again when its own files are
//! its folder's (the preview's), so that a change shows at once. A word
//! the phone's language lacks is English's; one English lacks too is its
//! key, for the developer to see. The bundles are the concurrent ones: an
//! app runs on whichever thread its embedder gives it.

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};

use crate::bindings::bek::phone::words::{self as wit, Arg};
use crate::own::OwnFiles;
use crate::state::AppState;

/// The translations read for a language: its own, then English's.
#[derive(Default)]
pub struct Words {
    language: String,
    bundles: Vec<FluentBundle<FluentResource>>,
}

impl std::fmt::Debug for Words {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Words({}, {} bundles)", self.language, self.bundles.len())
    }
}

impl Words {
    /// The word `key` in `language` (`uz`), given `args`, from `own`.
    pub fn word(
        &mut self,
        own: &OwnFiles,
        language: &str,
        key: &str,
        args: &[(String, Arg)],
    ) -> String {
        if self.language != language || matches!(own, OwnFiles::Folder(_)) {
            self.load(own, language);
        }
        let mut fluent = FluentArgs::new();
        for (name, arg) in args {
            let value = match arg {
                Arg::Number(number) => FluentValue::from(*number),
                Arg::Text(text) => FluentValue::from(text.clone()),
            };
            fluent.set(name.clone(), value);
        }
        let found = self.bundles.iter().find_map(|bundle| {
            let pattern = bundle.get_message(key)?.value()?;
            let mut errors = Vec::new();
            Some(bundle.format_pattern(pattern, Some(&fluent), &mut errors).into_owned())
        });
        found.unwrap_or_else(|| key.to_owned())
    }

    /// The translations of `language`, then English's, read.
    fn load(&mut self, own: &OwnFiles, language: &str) {
        language.clone_into(&mut self.language);
        self.bundles.clear();
        for named in [language, "en"] {
            if named == language && !self.bundles.is_empty() {
                continue;
            }
            if let Some(bundle) = bundle(own, named) {
                self.bundles.push(bundle);
            }
        }
    }
}

/// The bundle of `i18n/<language>.ftl`, if the app has it; what of it
/// cannot be read is left out, the rest kept.
fn bundle(own: &OwnFiles, language: &str) -> Option<FluentBundle<FluentResource>> {
    let text = own.get(&format!("i18n/{language}.ftl"))?;
    let resource = FluentResource::try_new(text).unwrap_or_else(|(partly, _)| partly);
    let mut bundle = FluentBundle::new_concurrent(vec![language.parse().ok()?]);
    // On a phone's screen, not in a paragraph of another direction: no
    // isolating marks around what is put in.
    bundle.set_use_isolating(false);
    bundle.add_resource(resource).ok()?;
    Some(bundle)
}

impl wit::Host for AppState {
    fn word(&mut self, key: String, args: Vec<(String, Arg)>) -> wasmtime::Result<String> {
        let language = self.context.locale.split(['-', '_']).next().unwrap_or("en").to_owned();
        Ok(self.words.word(&self.own, &language, &key, &args))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own() -> OwnFiles {
        let mut files = package::resources::Resources::new();
        let english = "hello = Hello\nnotes = { $count ->\n    [one] One note\n   *[other] { $count } notes\n}\nonly = Only English\n";
        files.insert("i18n/en.ftl".to_owned(), english.to_owned());
        files.insert(
            "i18n/uz.ftl".to_owned(),
            "hello = Salom\nnotes = { $count } ta eslatma\n".to_owned(),
        );
        OwnFiles::Packed(files)
    }

    #[test]
    fn a_word_is_the_phones_languages_else_englishs_else_its_key() {
        let (own, mut words) = (own(), Words::default());
        assert_eq!(words.word(&own, "uz", "hello", &[]), "Salom");
        assert_eq!(words.word(&own, "uz", "only", &[]), "Only English");
        assert_eq!(words.word(&own, "uz", "missing", &[]), "missing");
        assert_eq!(words.word(&own, "ru", "hello", &[]), "Hello");
        let one = [("count".to_owned(), Arg::Number(1.0))];
        let three = [("count".to_owned(), Arg::Number(3.0))];
        assert_eq!(words.word(&own, "en", "notes", &one), "One note");
        assert_eq!(words.word(&own, "en", "notes", &three), "3 notes");
        assert_eq!(words.word(&own, "uz", "notes", &three), "3 ta eslatma");
    }
}
