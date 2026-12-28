//! The caret of a text field, for an app that writes in the field itself: an
//! emoji of its own panel, a name completed, a word made bold.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

/// Where a field's caret is, or what of its text is selected: how many
/// characters (`char`s, not bytes) are before its start and before its end,
/// the same twice with nothing selected.
///
/// An app keeps the one it was told last ([`Node::on_caret`]) beside the
/// text, writes there, and shows both ([`Node::caret`]):
///
/// ```
/// # use bek_sdk::ui::Caret;
/// let (mut text, mut caret) = ("salom dunyo".to_owned(), Caret::at(5));
/// caret = caret.write(&mut text, " 👍🏽");
/// assert_eq!((text.as_str(), caret), ("salom 👍🏽 dunyo", Caret::at(8)));
/// caret = caret.erase(&mut text);
/// assert_eq!((text.as_str(), caret), ("salom  dunyo", Caret::at(6)));
/// ```
///
/// [`Node::on_caret`]: super::Node::on_caret
/// [`Node::caret`]: super::Node::caret
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Caret {
    pub from: usize,
    pub to: usize,
}

impl Caret {
    /// Before the character `place`, with nothing selected.
    #[must_use]
    pub const fn at(place: usize) -> Self {
        Self { from: place, to: place }
    }

    /// At the end of `text`.
    #[must_use]
    pub fn end_of(text: &str) -> Self {
        Self::at(text.chars().count())
    }

    /// What it is in `text`, in bytes: what is selected, or an empty range
    /// where the caret is. Past the end of `text`, its end.
    #[must_use]
    pub fn bytes(self, text: &str) -> Range<usize> {
        let byte = |place| text.char_indices().nth(place).map_or(text.len(), |(at, _)| at);
        byte(self.from.min(self.to))..byte(self.to.max(self.from))
    }

    /// `what` written in `text` there, in place of what is selected: where
    /// the caret is then, after it.
    #[must_use]
    pub fn write(self, text: &mut String, what: &str) -> Self {
        let range = self.bytes(text);
        let before = Self::end_of(&text[..range.start]).to;
        text.replace_range(range, what);
        Self::at(before + what.chars().count())
    }

    /// What is selected taken out of `text`, or with nothing selected the
    /// letter before the caret, or the emoji, of however many characters:
    /// where the caret is then.
    #[must_use]
    pub fn erase(self, text: &mut String) -> Self {
        let mut range = self.bytes(text);
        if range.is_empty() {
            let last = text[..range.start].graphemes(true).next_back();
            range.start -= last.map_or(0, str::len);
        }
        let caret = Self::end_of(&text[..range.start]);
        text.replace_range(range, "");
        caret
    }

    /// As a field is told of it, and tells: "from to".
    pub(super) fn said(self) -> String {
        format!("{} {}", self.from, self.to)
    }

    pub(super) fn told(told: &str) -> Self {
        let mut places = told.split(' ').map_while(|place| place.parse().ok());
        let from = places.next().unwrap_or_default();
        Self { from, to: places.next().unwrap_or(from) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::Node;

    #[test]
    fn what_is_written_takes_the_place_of_what_is_selected() {
        let mut text = "Oʻzbek tili".to_owned();
        let caret = Caret { from: 0, to: 6 }.write(&mut text, "🇺🇿");
        assert_eq!((text.as_str(), caret), ("🇺🇿 tili", Caret::at(2)));
        let caret = Caret { from: 0, to: 2 }.erase(&mut text);
        assert_eq!((text.as_str(), caret), (" tili", Caret::at(0)));
        assert_eq!((caret.erase(&mut text), text.as_str()), (Caret::at(0), " tili"));
        assert_eq!(Caret::at(99).write(&mut text, "!"), Caret::at(6), "no further than its end");
    }

    #[test]
    fn an_emoji_is_erased_whole() {
        for emoji in ["👍🏽", "❤️", "👨‍👩‍👧", "🇺🇿", "1️⃣"] {
            let mut text = format!("a{emoji}");
            let caret = Caret::end_of(&text).erase(&mut text);
            assert_eq!((text.as_str(), caret), ("a", Caret::at(1)), "{emoji}");
        }
    }

    #[test]
    fn a_field_tells_where_its_caret_is_and_is_told_where_to_have_it() {
        let caret = Caret { from: 2, to: 5 };
        let field: Node<Caret> = Node::new("input").caret(caret).on_caret(|caret| caret);
        assert!(field.attrs.contains(&("data-caret".to_owned(), "2 5".to_owned())));
        let (kind, make) = &field.handlers[0];
        assert_eq!((*kind, make("2 5"), make("3 3")), ("caret", caret, Caret::at(3)));
    }
}
