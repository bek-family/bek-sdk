//! A text field as its editor sees it: where its text goes on the page,
//! what may be done to it, and its text laid out as the field shows it.

use bek_dom::paint::Item;
use bek_dom::{Document, NodeId, layout};
use render::{Align, CaretPlace, Flow, Fonts, Paragraph, Span, SpanStyle};

use crate::text;

/// A password's characters as a field shows them.
pub const HIDDEN: char = '•';

/// A field by the page's last layout.
#[derive(Clone, Debug)]
pub struct Field {
    /// Its text's box, inside its padding, on the page.
    pub rect: layout::Rect,
    pub font: layout::Font,
    pub multiline: bool,
    pub password: bool,
    /// Its text may be selected and copied, not changed.
    pub readonly: bool,
    pub max_chars: Option<usize>,
}

impl Field {
    /// The field `id` as the page's last layout has it; none when it is
    /// not a text field there.
    pub fn of(document: &Document, id: NodeId) -> Option<Self> {
        let found = crate::layers::find(document.display_list(), &mut |item| match item {
            Item::Field {
                rect,
                node,
                font,
                multiline,
                password,
                disabled,
                readonly,
                max_chars,
                ..
            } if node == id => {
                let readonly = readonly || disabled;
                Some((Self { rect, font, multiline, password, readonly, max_chars }, rect))
            }
            _ => None,
        });
        found.map(|(field, rect)| Self { rect, ..field })
    }

    /// `value` laid out as the field shows it, in `style`: a text area's
    /// lines wrapped at its width, a line on one line however long.
    pub fn lay_out(
        &self,
        fonts: &mut Fonts,
        shown: &str,
        (style, width): (SpanStyle, f32),
    ) -> Paragraph {
        let flow = Flow {
            align: Align::Left,
            wrap: self.multiline,
            breaks: self.multiline,
            ellipsis: false,
        };
        fonts.paragraph(&[Span { text: shown, style }], flow, self.multiline.then_some(width))
    }

    /// Its text laid out in the page's own pixels.
    pub fn on_page(&self, fonts: &mut Fonts, value: &str) -> Paragraph {
        let shown = shown(value, self.password);
        self.lay_out(fonts, &shown, (text::style_of(&self.font), self.rect.w))
    }

    /// The top of its first line, from the top of its box, when its text's
    /// first line is `line` high: a text area's at the top, a line's in the
    /// middle.
    pub fn first_line(&self, height: f32, line: f32) -> f32 {
        if self.multiline { 0.0 } else { (height - line) / 2.0 }
    }
}

/// What a field shows of `value`: it, or a dot a character of a password.
pub fn shown(value: &str, password: bool) -> String {
    if password { value.chars().map(|_| HIDDEN).collect() } else { value.to_owned() }
}

/// The byte of `text` its `index`th character begins at; its end past
/// them.
pub fn byte_of(text: &str, index: usize) -> usize {
    text.char_indices().nth(index).map_or(text.len(), |(byte, _)| byte)
}

/// How many characters of `text` come before its byte `byte`.
pub fn char_of(text: &str, byte: usize) -> usize {
    text.char_indices().take_while(|(at, _)| *at < byte).count()
}

/// The caret's part of its line: as tall as its text, in the line's middle.
pub fn caret_box(place: CaretPlace, size: f32) -> (f32, f32) {
    let height = (size * 1.25).min(place.height);
    (place.top + (place.height - height) / 2.0, height)
}
