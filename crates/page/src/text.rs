//! Text of a page as `render` lays it out: bek-host's paragraphs turned into
//! rich text, and measured for its layout.

use std::cell::RefCell;
use std::collections::HashMap;

use bek_dom::layout::{self, Paragraph};
use render::{Align, Face, Flow, FontWeight, Fonts, Span, SpanStyle};

use crate::color;

/// Measures a page's text with the system's fonts while it is laid out.
/// Layout asks for the same text many times, so sizes are kept for the
/// pass.
pub struct Measure<'a> {
    fonts: RefCell<&'a mut Fonts>,
    sizes: RefCell<HashMap<String, (f32, f32)>>,
}

impl<'a> Measure<'a> {
    pub fn new(fonts: &'a mut Fonts) -> Self {
        Self { fonts: RefCell::new(fonts), sizes: RefCell::new(HashMap::new()) }
    }

    fn laid_out(&self, paragraph: &Paragraph, flow: Flow, width: Option<f32>) -> render::Paragraph {
        let rich = Rich::of(paragraph);
        self.fonts.borrow_mut().paragraph(&rich.spans(), flow, width)
    }
}

impl layout::Fonts for Measure<'_> {
    fn measure(&self, paragraph: &Paragraph, width: Option<f32>) -> (f32, f32) {
        let key = format!("{paragraph:?}|{width:?}");
        if let Some(&size) = self.sizes.borrow().get(&key) {
            return size;
        }
        let size = self.laid_out(paragraph, flow_of(paragraph), width).size();
        self.sizes.borrow_mut().insert(key, size);
        size
    }

    fn min_width(&self, paragraph: &Paragraph) -> f32 {
        // Wrapped at no width at all, each word is a line: the widest is
        // the narrowest the paragraph can be.
        let flow = Flow { wrap: true, ..flow_of(paragraph) };
        self.laid_out(paragraph, flow, Some(0.0)).size().0
    }

    fn run_at(&self, paragraph: &Paragraph, width: f32, x: f32, y: f32) -> Option<usize> {
        self.laid_out(paragraph, flow_of(paragraph), Some(width)).span_at(x, y)
    }
}

/// How a paragraph's lines are made, as its element says.
pub fn flow_of(paragraph: &Paragraph) -> Flow {
    let align = match paragraph.align {
        layout::Align::Left => Align::Left,
        layout::Align::Center => Align::Center,
        layout::Align::Right => Align::Right,
    };
    Flow { align, wrap: paragraph.wrap, ellipsis: paragraph.ellipsis }
}

/// A page's paragraph as rich text: each run's text and look.
pub struct Rich<'a> {
    texts: Vec<&'a str>,
    styles: Vec<SpanStyle>,
}

impl<'a> Rich<'a> {
    pub fn of(paragraph: &'a Paragraph) -> Self {
        let texts = paragraph.runs.iter().map(|run| run.text.as_str()).collect();
        let styles = paragraph.runs.iter().map(|run| style_of(&run.font)).collect();
        Self { texts, styles }
    }

    pub fn spans(&self) -> Vec<Span<'_>> {
        self.texts.iter().zip(&self.styles).map(|(text, &style)| Span { text, style }).collect()
    }
}

/// A run's font as a span's look. The system's typeface has no italic
/// and no monospace: those are drawn upright, in Inter.
pub fn style_of(font: &layout::Font) -> SpanStyle {
    let weight = if font.bold { FontWeight::SemiBold } else { FontWeight::Regular };
    SpanStyle {
        size: font.size,
        line_height: font.line.max(font.size),
        weight,
        color: color::of(font.color),
        letter_spacing: font.letter_spacing,
        underline: font.decoration & bek_dom::style::UNDERLINE != 0,
        line_through: font.decoration & bek_dom::style::LINE_THROUGH != 0,
        face: Face::Text,
    }
}

/// A placeholder's look: the field's own, faded.
pub fn faded(style: SpanStyle) -> SpanStyle {
    SpanStyle { color: style.color.with_alpha(style.color.alpha / 2), ..style }
}
