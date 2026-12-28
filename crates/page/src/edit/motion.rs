//! Where the caret goes: a character, a word or a line along, to the
//! start or the end; and what Backspace and Delete reach.

use render::Fonts;
use unicode_segmentation::UnicodeSegmentation;

use super::{Editor, Field, byte_of, char_of, shown};

/// Where the caret moves to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    /// A letter along, or an emoji, of however many characters it is.
    Left,
    Right,
    /// To the start of the word before it, or of its own.
    WordLeft,
    /// To the end of the word after it, or of its own.
    WordRight,
    /// To its line's start, or its end, as the field shows the line.
    LineStart,
    LineEnd,
    /// A line up or down in a text area, as near its place across as
    /// there is; to the start or the end of a line's.
    Up,
    Down,
    /// To the text's start, or its end.
    Start,
    End,
}

/// What Backspace and Delete take, with nothing selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Erase {
    Back,
    Forward,
    WordBack,
    WordForward,
}

impl Erase {
    /// Where what it takes reaches from the caret.
    pub(super) fn motion(self) -> Motion {
        match self {
            Erase::Back => Motion::Left,
            Erase::Forward => Motion::Right,
            Erase::WordBack => Motion::WordLeft,
            Erase::WordForward => Motion::WordRight,
        }
    }
}

/// The character `motion` takes the caret of `editor` before, what is
/// selected stretched with it if `select`.
pub(super) fn target(
    editor: &Editor,
    field: &Field,
    fonts: &mut Fonts,
    (motion, select): (Motion, bool),
) -> usize {
    let (caret, length) = (editor.caret, editor.length());
    let (from, to) = editor.selection();
    let selected = from != to && !select;
    let chars: Vec<char> = editor.value.chars().collect();
    match motion {
        // With text selected, the arrows go to its ends, as browsers do.
        Motion::Left if selected => from,
        Motion::Right if selected => to,
        Motion::Left | Motion::Right if field.password => {
            if motion == Motion::Left {
                caret.saturating_sub(1)
            } else {
                (caret + 1).min(length)
            }
        }
        Motion::Left => caret - letter(&chars[..caret], true),
        Motion::Right => caret + letter(&chars[caret..], false),
        Motion::WordLeft if field.password => 0,
        Motion::WordRight if field.password => length,
        Motion::WordLeft => word_start(&chars, caret),
        Motion::WordRight => word_end(&chars, caret),
        Motion::Start => 0,
        Motion::End => length,
        Motion::LineStart | Motion::LineEnd | Motion::Up | Motion::Down if !field.multiline => {
            if matches!(motion, Motion::LineStart | Motion::Up) { 0 } else { length }
        }
        Motion::LineStart | Motion::LineEnd | Motion::Up | Motion::Down => {
            on_lines(editor, field, fonts, motion)
        }
    }
}

/// Where a motion over a text area's lines takes the caret, as they are
/// laid out.
fn on_lines(editor: &Editor, field: &Field, fonts: &mut Fonts, motion: Motion) -> usize {
    let paragraph = field.on_page(fonts, &editor.value);
    let text = shown(&editor.value, field.password);
    let place = paragraph.caret(byte_of(&text, editor.caret));
    let middle = place.top + place.height / 2.0;
    let byte = match motion {
        Motion::LineStart => paragraph.offset_at(-1.0, middle),
        Motion::LineEnd => paragraph.offset_at(f32::MAX / 4.0, middle),
        Motion::Up if place.top <= 0.0 => 0,
        Motion::Up => paragraph.offset_at(place.x, middle - place.height),
        _ => paragraph.offset_at(place.x, middle + place.height),
    };
    char_of(&text, byte)
}

/// How many of `chars` their last letter is, or their first: an emoji of
/// several, a flag, a letter with its marks, is one.
fn letter(chars: &[char], last: bool) -> usize {
    let text: String = chars.iter().collect();
    let mut letters = text.graphemes(true);
    let letter = if last { letters.next_back() } else { letters.next() };
    letter.map_or(0, |letter| letter.chars().count())
}

/// Whether `c` is part of a word.
fn wordy(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The start of the word before `at`, or of the one it is in.
fn word_start(chars: &[char], at: usize) -> usize {
    let mut at = at.min(chars.len());
    while at > 0 && !wordy(chars[at - 1]) {
        at -= 1;
    }
    while at > 0 && wordy(chars[at - 1]) {
        at -= 1;
    }
    at
}

/// The end of the word after `at`, or of the one it is in.
fn word_end(chars: &[char], at: usize) -> usize {
    let mut at = at.min(chars.len());
    while at < chars.len() && !wordy(chars[at]) {
        at += 1;
    }
    while at < chars.len() && wordy(chars[at]) {
        at += 1;
    }
    at
}

/// The word around character `at` of `value`, as a double click selects
/// it: the run of word characters, or of others, it is in; all of a
/// password.
pub(super) fn word_around(value: &str, at: usize, password: bool) -> (usize, usize) {
    let chars: Vec<char> = value.chars().collect();
    if password || chars.is_empty() {
        return (0, chars.len());
    }
    // The character clicked on: the one after the place, or at the end the
    // one before it.
    let on = at.min(chars.len() - 1);
    let kind = wordy(chars[on]);
    let mut from = on;
    while from > 0 && wordy(chars[from - 1]) == kind {
        from -= 1;
    }
    let mut to = on + 1;
    while to < chars.len() && wordy(chars[to]) == kind {
        to += 1;
    }
    (from, to)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chars(text: &str) -> Vec<char> {
        text.chars().collect()
    }

    #[test]
    fn words_are_found_from_either_side() {
        let text = chars("salom, dunyo  bek");
        assert_eq!(word_start(&text, 17), 14);
        assert_eq!(word_start(&text, 14), 7, "from a word's start: the one before");
        assert_eq!(word_start(&text, 3), 0);
        assert_eq!(word_end(&text, 0), 5);
        assert_eq!(word_end(&text, 5), 12, "past the comma and the space");
        assert_eq!(word_end(&text, 17), 17);
    }

    #[test]
    fn a_double_click_selects_its_word() {
        assert_eq!(word_around("salom dunyo", 2, false), (0, 5));
        assert_eq!(word_around("salom dunyo", 8, false), (6, 11));
        assert_eq!(word_around("salom dunyo", 11, false), (6, 11), "past the end: the last");
        assert_eq!(word_around("a  b", 1, false), (1, 3), "the spaces between");
        assert_eq!(word_around("hunter2", 3, true), (0, 7), "all of a password");
        assert_eq!(word_around("", 0, false), (0, 0));
    }
}
