//! The field in focus, drawn with its caret and what is selected in it,
//! its text scrolled to keep the caret in sight.

use bek_dom::paint::Item;
use render::{CaretPlace, Color, Rect, SpanStyle};

use crate::color;
use crate::edit::{Field, byte_of, caret_box, shown};
use crate::painter::Painter;

/// How much of the caret's colour is under what is selected.
const SELECTED: u8 = 0x47;
/// The caret's width, in the page's pixels.
const CARET: f32 = 2.0;

/// The field `item`, the editor's, drawn.
pub fn field(painter: &mut Painter<'_>, item: &Item) {
    let Some((field, value, placeholder)) = field_of(item) else {
        return;
    };
    let (caret_color, hint) = colors_of(item);
    let Some((editor, now)) = painter.editor.take() else {
        return;
    };
    let place = painter.place(&field.rect);
    let style = painter.style(&field.font);
    let empty = value.is_empty();
    let text = if empty { placeholder.to_owned() } else { shown(value, field.password) };
    let look = if empty { SpanStyle { color: hint, ..style } } else { style };
    let paragraph = field.lay_out(painter.fonts, &text, (look, place.width));
    let caret = paragraph.caret(if empty { 0 } else { byte_of(&text, editor.caret()) });
    let width = (CARET * painter.scale).max(1.0);
    let scroll =
        scrolled(&field, (place, paragraph.size()), (caret, width), editor.scroll, painter.scale);
    editor.scroll = (scroll.0 / painter.scale, scroll.1 / painter.scale);
    let origin =
        (place.x - scroll.0, place.y + field.first_line(place.height, caret.height) - scroll.1);
    painter.canvas.push_clip(place);
    let (from, to) = editor.selection();
    if from < to && !empty {
        let lit = paragraph.highlights(byte_of(&text, from), byte_of(&text, to));
        for lit in lit {
            let lit = Rect::new(origin.0 + lit.x, origin.1 + lit.y, lit.width, lit.height);
            painter.canvas.fill(lit, 0.0, caret_color.with_alpha(SELECTED));
        }
    }
    painter.canvas.paragraph(painter.fonts, &paragraph, origin);
    if from == to && editor.caret_on(now) {
        let (y, height) = caret_box(caret, look.size);
        let bar = Rect::new(origin.0 + caret.x, origin.1 + y, width, height);
        painter.canvas.fill(bar, 0.0, caret_color);
    }
    painter.canvas.pop_clip();
    painter.editor = Some((editor, now));
}

/// The colours of a field item's caret and of its placeholder.
fn colors_of(item: &Item) -> (Color, Color) {
    let Item::Field { caret, hint, .. } = item else {
        return (Color::BLACK, Color::BLACK);
    };
    (color::of(*caret), color::of(*hint))
}

/// A field item as its editor sees it, with its value and placeholder.
fn field_of(item: &Item) -> Option<(Field, &str, &str)> {
    let Item::Field {
        rect,
        value,
        placeholder,
        font,
        multiline,
        password,
        disabled,
        readonly,
        max_chars,
        ..
    } = item
    else {
        return None;
    };
    let field = Field {
        rect: *rect,
        font: *font,
        multiline: *multiline,
        password: *password,
        readonly: *readonly || *disabled,
        max_chars: *max_chars,
    };
    Some((field, value, placeholder))
}

/// How far the text is scrolled, in the canvas's pixels, to show its
/// caret: a line sideways, a text area down; no further than its text
/// goes.
fn scrolled(
    field: &Field,
    (place, (wide, high)): (Rect, (f32, f32)),
    (caret, width): (CaretPlace, f32),
    (across, down): (f32, f32),
    scale: f32,
) -> (f32, f32) {
    if field.multiline {
        let down = (down * scale).min(caret.top).max(caret.top + caret.height - place.height);
        (0.0, down.clamp(0.0, (high - place.height).max(0.0)))
    } else {
        let across = (across * scale).min(caret.x).max(caret.x + width - place.width);
        (across.clamp(0.0, (wide + width - place.width).max(0.0)), 0.0)
    }
}
