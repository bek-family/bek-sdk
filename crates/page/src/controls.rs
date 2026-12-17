//! Form controls inside the boxes their page's CSS drew: a field's text, a
//! select's choice, a checkbox's tick, a slider, a progress bar, and a
//! list item's marker.

use bek_dom::layout;
use bek_dom::paint::Item;
use bek_dom::style::ListStyle;
use render::{Align, Color, Flow, Rect, Span, SpanStyle};

use crate::edit::HIDDEN;
use crate::painter::Painter;
use crate::{color, text};

mod edited;

/// A slider's track, as thick as Material's.
const TRACK: f32 = 4.0;
/// A slider's handle at its largest: its radius.
const HANDLE: f32 = 10.0;

/// The controls of the display list; other items are not drawn here.
pub fn draw(painter: &mut Painter<'_>, item: &Item) {
    match item {
        Item::Field { .. } => text_field(painter, item),
        Item::Select { rect, options, selected, font, .. } => {
            let choice = options.get(*selected).map_or("", String::as_str);
            select(painter, painter.place(rect), choice, font);
        }
        Item::Check { rect, checked, switch: true, .. } => {
            knob(painter, painter.place(rect), *checked);
        }
        Item::Check { rect, checked, radio, mark, .. } => {
            if *checked {
                check(painter, painter.place(rect), *radio, color::of(*mark));
            }
        }
        Item::Range { rect, fraction, accent, track, .. } => {
            let colors = (color::of(*accent), color::of(*track));
            range(painter, painter.place(rect), *fraction, colors);
        }
        Item::Progress { rect, radius, fraction, color: bar } => {
            let place = painter.place(rect);
            let done = Rect { width: place.width * fraction.clamp(0.0, 1.0), ..place };
            let radius = radius.map(|corner| painter.px(corner));
            painter.canvas.fill(done, render::Corners(radius), color::of(*bar));
        }
        Item::Marker { rect, kind, ordinal, font, line } => {
            let line = painter.px(*line);
            marker(painter, painter.place(rect), (*kind, *ordinal), font, line);
        }
        _ => {}
    }
}

/// A text field: the one being edited with its caret, another as it is.
fn text_field(painter: &mut Painter<'_>, item: &Item) {
    let Item::Field { rect, node, value, placeholder, font, multiline, password, .. } = item else {
        return;
    };
    let editing = painter.editor.as_ref().is_some_and(|(editor, _)| editor.field() == Some(*node));
    if editing {
        edited::field(painter, item);
    } else {
        let place = painter.place(rect);
        field(painter, place, (value, placeholder), font, (*multiline, *password));
    }
}

/// A field's value, or its placeholder faded; one line in the middle of
/// its box, or a text area's lines from its top.
fn field(
    painter: &mut Painter<'_>,
    rect: Rect,
    (value, placeholder): (&str, &str),
    font: &layout::Font,
    (multiline, password): (bool, bool),
) {
    let mut style = painter.style(font);
    let shown: String = if value.is_empty() {
        style = text::faded(style);
        placeholder.to_owned()
    } else if password {
        value.chars().map(|_| HIDDEN).collect()
    } else {
        value.to_owned()
    };
    let flow =
        Flow { align: Align::Left, wrap: multiline, breaks: multiline, ellipsis: !multiline };
    let laid_out = painter.fonts.paragraph(&[Span { text: &shown, style }], flow, Some(rect.width));
    let height = laid_out.size().1;
    let top = if multiline { rect.y } else { rect.center_y() - height / 2.0 };
    painter.canvas.push_clip(rect);
    painter.canvas.paragraph(painter.fonts, &laid_out, (rect.x, top));
    painter.canvas.pop_clip();
}

/// The chosen option, and an arrow at the right that says there are
/// others.
fn select(painter: &mut Painter<'_>, rect: Rect, choice: &str, font: &layout::Font) {
    let style = painter.style(font);
    let arrow = style.size * 0.35;
    let flow = Flow { align: Align::Left, wrap: false, breaks: false, ellipsis: true };
    let width = (rect.width - arrow * 3.0).max(0.0);
    let laid_out = painter.fonts.paragraph(&[Span { text: choice, style }], flow, Some(width));
    let top = rect.center_y() - laid_out.size().1 / 2.0;
    painter.canvas.paragraph(painter.fonts, &laid_out, (rect.x, top));
    let (x, y) = (rect.right() - arrow * 1.5, rect.center_y());
    let triangle =
        [(x - arrow, y - arrow / 2.0), (x + arrow, y - arrow / 2.0), (x, y + arrow / 2.0)];
    painter.canvas.fill_polygon(&triangle, style.color);
}

/// A switch's knob on its track (the box, drawn by its style): white, a
/// little shadow under it, at the right when it is on.
fn knob(painter: &mut Painter<'_>, track: Rect, on: bool) {
    let inset = track.height / 2.0;
    let x = if on { track.right() - inset } else { track.x + inset };
    let radius = track.height * 0.4;
    let disc = Rect::centered(x, track.center_y(), 2.0 * radius);
    let shadow = render::Shadow {
        offset: (0.0, radius * 0.1),
        blur: radius * 0.3,
        spread: 0.0,
        color: Color::argb(0x33_00_00_00),
    };
    painter.canvas.shadow(disc, radius, shadow);
    painter.canvas.fill(disc, radius, Color::WHITE);
}

/// A radio's dot, or a checkbox's tick.
fn check(painter: &mut Painter<'_>, rect: Rect, radio: bool, mark: Color) {
    let size = rect.width.min(rect.height);
    let (x, y) = (rect.center_x(), rect.center_y());
    if radio {
        painter.canvas.fill_circle((x, y), size * 0.25, mark);
        return;
    }
    // A tick: a short stroke down to the right, then a long one up.
    let unit = size / 12.0;
    let tick = [
        (x - 4.0 * unit, y),
        (x - unit, y + 3.0 * unit),
        (x + 4.5 * unit, y - 2.5 * unit),
        (x + 3.0 * unit, y - 4.0 * unit),
        (x - unit, y),
        (x - 2.5 * unit, y - 1.5 * unit),
    ];
    painter.canvas.fill_polygon(&tick, mark);
}

/// A slider: its track, the part up to its value in the accent, and its
/// handle there.
fn range(painter: &mut Painter<'_>, rect: Rect, fraction: f32, (accent, track): (Color, Color)) {
    let middle = rect.center_y();
    let thick = painter.px(TRACK);
    let handle = (rect.height / 2.0).clamp(thick, painter.px(HANDLE));
    let bar = Rect::new(rect.x, middle - thick / 2.0, rect.width, thick);
    painter.canvas.fill(bar, thick / 2.0, track);
    let x = rect.x + rect.width * fraction.clamp(0.0, 1.0);
    painter.canvas.fill(Rect { width: x - rect.x, ..bar }, thick / 2.0, accent);
    painter.canvas.fill_circle((x, middle), handle, accent);
}

/// A list item's bullet or number, left of its box, on its first line.
fn marker(
    painter: &mut Painter<'_>,
    rect: Rect,
    (kind, ordinal): (ListStyle, u32),
    font: &layout::Font,
    line: f32,
) {
    let style = painter.style(font);
    let middle = rect.y + line / 2.0;
    let size = style.size * 0.3;
    let x = rect.x - style.size * 0.8;
    match kind {
        ListStyle::None => {}
        ListStyle::Disc => painter.canvas.fill_circle((x, middle), size / 2.0, style.color),
        ListStyle::Circle => {
            let ring = Rect::centered(x, middle, size);
            painter.canvas.stroke_inside(ring, size / 2.0, painter.px(1.0), style.color);
        }
        ListStyle::Square => painter.canvas.fill(Rect::centered(x, middle, size), 0.0, style.color),
        ListStyle::Decimal => {
            let label = format!("{ordinal}.");
            number(painter, &label, style, (rect.x - style.size * 0.4, rect.y));
        }
    }
}

/// A list item's number, its right edge at `x`.
fn number(painter: &mut Painter<'_>, label: &str, style: SpanStyle, (right, top): (f32, f32)) {
    let flow = Flow { align: Align::Left, wrap: false, breaks: false, ellipsis: false };
    let laid_out = painter.fonts.paragraph(&[Span { text: label, style }], flow, None);
    let width = laid_out.size().0;
    painter.canvas.paragraph(painter.fonts, &laid_out, (right - width, top));
}
