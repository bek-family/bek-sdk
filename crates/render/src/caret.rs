//! Where a text field's caret goes in a paragraph laid out: the place in
//! its text a click lands on, the caret's place before a character, and
//! the boxes that show a stretch of it selected. Places in the text are
//! byte offsets into it, its lines joined by their line breaks.

use cosmic_text::Cursor;

use crate::{Paragraph, Rect};

/// Where the caret is drawn: its left, and its line's top and height,
/// from the paragraph's top-left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CaretPlace {
    pub x: f32,
    pub top: f32,
    pub height: f32,
}

impl Paragraph {
    /// The place in the text a caret put at (`x`, `y`) from the
    /// paragraph's top-left goes to: before the character whose nearer
    /// half that is; the line's start or end left or right of it, the
    /// first line above them all, the last below.
    #[must_use]
    pub fn offset_at(&self, x: f32, y: f32) -> usize {
        match self.buffer.hit(x, y) {
            Some(cursor) => self.offset_of(cursor),
            None => self.text_len(),
        }
    }

    /// Where the caret before `offset` is drawn.
    #[must_use]
    pub fn caret(&self, offset: usize) -> CaretPlace {
        let cursor = self.cursor_of(offset);
        let found =
            self.buffer.layout_runs().filter(|run| run.line_i == cursor.line).find_map(|run| {
                let x = run.cursor_position(&cursor)?;
                Some(CaretPlace { x, top: run.line_top, height: run.line_height })
            });
        found.unwrap_or(CaretPlace { x: 0.0, top: 0.0, height: self.buffer.metrics().line_height })
    }

    /// The boxes that show the text from `from` to `to` selected, from the
    /// paragraph's top-left: one a line, or more where right-to-left
    /// text interleaves.
    #[must_use]
    pub fn highlights(&self, from: usize, to: usize) -> Vec<Rect> {
        let (from, to) = (from.min(to), from.max(to));
        let (start, end) = (self.cursor_of(from), self.cursor_of(to));
        self.buffer
            .layout_runs()
            .filter(|run| (start.line..=end.line).contains(&run.line_i))
            .flat_map(|run| {
                let (top, height) = (run.line_top, run.line_height);
                run.highlight(start, end).map(move |(x, width)| Rect::new(x, top, width, height))
            })
            .collect()
    }

    /// How long its text is, in bytes, its lines' breaks counted.
    fn text_len(&self) -> usize {
        self.buffer.lines.iter().map(|line| line.text().len() + line.ending().as_str().len()).sum()
    }

    /// The place `offset` as a line and a byte of it; past the end, the
    /// end.
    fn cursor_of(&self, offset: usize) -> Cursor {
        let last = self.buffer.lines.len().saturating_sub(1);
        let mut start = 0;
        for (index, line) in self.buffer.lines.iter().enumerate() {
            let length = line.text().len();
            if offset <= start + length || index == last {
                return Cursor::new(index, offset.saturating_sub(start).min(length));
            }
            start += length + line.ending().as_str().len();
        }
        Cursor::new(0, 0)
    }

    /// A line and a byte of it, as a place in the whole text.
    fn offset_of(&self, cursor: Cursor) -> usize {
        let before: usize = self
            .buffer
            .lines
            .iter()
            .take(cursor.line)
            .map(|line| line.text().len() + line.ending().as_str().len())
            .sum();
        before + cursor.index
    }
}

#[cfg(test)]
mod tests {
    use crate::{Align, Color, Flow, FontWeight, Fonts, Span, SpanStyle};

    fn laid_out(fonts: &mut Fonts, text: &str, wrap: Option<f32>) -> crate::Paragraph {
        let style = SpanStyle::new(16.0, FontWeight::Regular, Color::BLACK);
        let flow =
            Flow { align: Align::Left, wrap: wrap.is_some(), breaks: false, ellipsis: false };
        fonts.paragraph(&[Span { text, style }], flow, wrap)
    }

    #[test]
    fn a_caret_goes_where_it_is_put() {
        let mut fonts = Fonts::new();
        let paragraph = laid_out(&mut fonts, "hello world", None);
        let after_hello = paragraph.caret(5).x;
        assert!(after_hello > 0.0, "the caret after a word is right of the start");
        assert_eq!(paragraph.caret(0).x, 0.0);
        assert_eq!(paragraph.offset_at(after_hello + 0.5, 4.0), 5, "a click by it puts it back");
        assert_eq!(paragraph.offset_at(-10.0, 4.0), 0, "left of the text: its start");
        assert_eq!(paragraph.offset_at(10_000.0, 4.0), 11, "right of it: its end");
        assert!(paragraph.caret(11).x > after_hello);
    }

    #[test]
    fn lines_count_their_breaks() {
        let mut fonts = Fonts::new();
        let paragraph = laid_out(&mut fonts, "ab\ncd", Some(400.0));
        let second = paragraph.caret(3);
        assert_eq!(second.x, 0.0, "the start of the second line");
        assert!(second.top > 0.0, "is under the first");
        let below = paragraph.offset_at(1.0, second.top + 1.0);
        assert_eq!(below, 3);
        assert_eq!(paragraph.offset_at(10_000.0, second.top + 1.0), 5);
    }

    #[test]
    fn a_selection_is_shown_on_each_line_it_covers() {
        let mut fonts = Fonts::new();
        let paragraph = laid_out(&mut fonts, "one\ntwo\nthree", Some(400.0));
        let boxes = paragraph.highlights(1, 6);
        assert_eq!(boxes.len(), 2, "a stretch over a break is shown on both lines");
        assert!(paragraph.highlights(4, 4).is_empty(), "nothing selected shows nothing");
        let reversed = paragraph.highlights(6, 1);
        assert_eq!(reversed, boxes, "either end may come first");
    }

    #[test]
    fn an_empty_text_has_its_caret_at_the_start() {
        let mut fonts = Fonts::new();
        let paragraph = laid_out(&mut fonts, "", None);
        let caret = paragraph.caret(0);
        assert_eq!(caret.x, 0.0);
        assert!(caret.height > 0.0);
    }
}
