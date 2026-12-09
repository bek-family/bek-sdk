//! Rich text: spans in their own sizes, weights and colors, laid out as
//! one block, wrapped at a width or cut with an ellipsis, aligned left,
//! centered or right. What an app's page writes.

use cosmic_text::{
    Align as CosmicAlign, Attrs, Buffer, Ellipsize, EllipsizeHeightLimit, Family, LayoutRun,
    Metrics, Shaping, Wrap,
};

use crate::text::{FILLED_ICONS, ICONS, weight_of};
use crate::{Align, Canvas, Color, FontWeight, Fonts, Rect};

/// How a span of text looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpanStyle {
    /// The font's size, in pixels.
    pub size: f32,
    /// The height of its lines, in pixels.
    pub line_height: f32,
    pub weight: FontWeight,
    pub color: Color,
    /// Extra space after each character, in pixels.
    pub letter_spacing: f32,
    pub underline: bool,
    pub line_through: bool,
    pub face: Face,
}

/// What a span is written in: the system's typeface, or an icon font, its
/// text then the icons' characters ([`crate::icon_char`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Face {
    #[default]
    Text,
    Icons,
    FilledIcons,
}

impl SpanStyle {
    /// As large `scale` times, if it is text; an icon as it is.
    #[must_use]
    pub fn scaled(self, scale: f32) -> Self {
        if self.face != Face::Text || (scale - 1.0).abs() < f32::EPSILON {
            return self;
        }
        let (size, line_height) = (self.size * scale, self.line_height * scale);
        Self { size, line_height, letter_spacing: self.letter_spacing * scale, ..self }
    }

    /// Plain text of `size`, its lines 1.25 times as high.
    #[must_use]
    pub fn new(size: f32, weight: FontWeight, color: Color) -> Self {
        Self {
            size,
            line_height: size * 1.25,
            weight,
            color,
            letter_spacing: 0.0,
            underline: false,
            line_through: false,
            face: Face::Text,
        }
    }
}

/// A piece of text in one style.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span<'a> {
    pub text: &'a str,
    pub style: SpanStyle,
}

/// How a paragraph's lines are made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flow {
    pub align: Align,
    /// Wrapped at its width; else one line a paragraph.
    pub wrap: bool,
    /// Cut with "…" where it overflows its width.
    pub ellipsis: bool,
}

/// Text laid out, ready to measure and draw.
pub struct Paragraph {
    pub(crate) buffer: Buffer,
    styles: Vec<SpanStyle>,
}

impl Fonts {
    /// `spans` laid out as one paragraph, at most `width` wide, or as wide
    /// as they like.
    pub fn paragraph(&mut self, spans: &[Span<'_>], flow: Flow, width: Option<f32>) -> Paragraph {
        let scale = self.text_scale;
        let scaled: Vec<Span<'_>> = spans
            .iter()
            .map(|span| Span { text: span.text, style: span.style.scaled(scale) })
            .collect();
        let spans = scaled.as_slice();
        let first = spans
            .first()
            .map_or(SpanStyle::new(16.0, FontWeight::Regular, Color::BLACK), |span| span.style);
        let mut buffer = Buffer::new(&mut self.system, metrics_of(&first));
        buffer.set_size(width, None);
        // As CSS wraps by default: between words only; a word longer than the
        // line overflows it.
        buffer.set_wrap(if flow.wrap { Wrap::Word } else { Wrap::None });
        if flow.ellipsis {
            buffer.set_ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)));
        }
        let rich =
            spans.iter().enumerate().map(|(index, span)| (span.text, attrs_of(&span.style, index)));
        let default = attrs_of(&first, 0);
        buffer.set_rich_text(rich, &default, Shaping::Advanced, Some(align_of(flow.align)));
        buffer.shape_until_scroll(&mut self.system, false);
        Paragraph { buffer, styles: spans.iter().map(|span| span.style).collect() }
    }
}

impl Paragraph {
    /// Its widest line's width and its lines' height together.
    #[must_use]
    pub fn size(&self) -> (f32, f32) {
        self.buffer.layout_runs().fold((0.0, 0.0), |(width, height), run| {
            (f32::max(width, run.line_w), f32::max(height, run.line_top + run.line_height))
        })
    }

    /// The span at (`x`, `y`) from the paragraph's top-left; `None` between
    /// or past them.
    #[must_use]
    pub fn span_at(&self, x: f32, y: f32) -> Option<usize> {
        let run = self
            .buffer
            .layout_runs()
            .find(|run| y >= run.line_top && y < run.line_top + run.line_height)?;
        run.glyphs
            .iter()
            .find(|glyph| x >= glyph.x && x < glyph.x + glyph.w)
            .map(|glyph| glyph.metadata)
    }
}

impl Canvas {
    /// A paragraph, its top-left at `origin`.
    pub fn paragraph(&mut self, fonts: &mut Fonts, paragraph: &Paragraph, origin: (f32, f32)) {
        let color_of =
            |span: usize| paragraph.styles.get(span).map_or(Color::BLACK, |style| style.color);
        for run in paragraph.buffer.layout_runs() {
            self.glyphs(fonts, &run, origin, color_of);
            self.decorations(&run, &paragraph.styles, origin);
        }
    }

    /// Underlines and lines through, under and across the glyphs of spans
    /// that ask for them.
    fn decorations(&mut self, run: &LayoutRun<'_>, styles: &[SpanStyle], (left, top): (f32, f32)) {
        for glyph in run.glyphs {
            let Some(style) = styles.get(glyph.metadata) else {
                continue;
            };
            let thickness = (style.size / 16.0).max(1.0);
            let baseline = top + run.line_y;
            let mut line = |y: f32| {
                let rect = Rect::new(left + glyph.x, y, glyph.w, thickness);
                self.fill(rect, 0.0, style.color);
            };
            if style.underline {
                line(baseline + style.size * 0.1);
            }
            if style.line_through {
                line(baseline - style.size * 0.3);
            }
        }
    }
}

fn metrics_of(style: &SpanStyle) -> Metrics {
    Metrics::new(style.size.max(1.0), style.line_height.max(1.0))
}

fn attrs_of(style: &SpanStyle, span: usize) -> Attrs<'static> {
    let family = match style.face {
        Face::Text => Family::SansSerif,
        Face::Icons => Family::Name(ICONS),
        Face::FilledIcons => Family::Name(FILLED_ICONS),
    };
    Attrs::new()
        .family(family)
        .weight(weight_of(style.weight))
        .metrics(metrics_of(style))
        .letter_spacing(style.letter_spacing)
        .metadata(span)
}

fn align_of(align: Align) -> CosmicAlign {
    match align {
        Align::Left => CosmicAlign::Left,
        Align::Center => CosmicAlign::Center,
        Align::Right => CosmicAlign::Right,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(text: &str, size: f32) -> Span<'_> {
        Span { text, style: SpanStyle::new(size, FontWeight::Regular, Color::WHITE) }
    }

    fn flow(wrap: bool) -> Flow {
        Flow { align: Align::Left, wrap, ellipsis: false }
    }

    #[test]
    fn wrapped_text_is_taller_and_narrower() {
        let mut fonts = Fonts::new();
        let text = [span("one two three four five six seven", 16.0)];
        let (wide, one_line) = fonts.paragraph(&text, flow(true), None).size();
        let (narrow, lines) = fonts.paragraph(&text, flow(true), Some(80.0)).size();
        assert!(narrow <= 80.0 && narrow < wide);
        assert!(lines > one_line * 2.0);
    }

    #[test]
    fn a_tap_lands_on_the_span_under_it() {
        let mut fonts = Fonts::new();
        let paragraph =
            fonts.paragraph(&[span("left ", 16.0), span("right", 16.0)], flow(false), None);
        let (width, height) = paragraph.size();
        assert_eq!(paragraph.span_at(2.0, height / 2.0), Some(0));
        assert_eq!(paragraph.span_at(width - 2.0, height / 2.0), Some(1));
        assert_eq!(paragraph.span_at(width + 10.0, height / 2.0), None);
    }

    #[test]
    fn a_larger_span_makes_its_line_taller() {
        let mut fonts = Fonts::new();
        let (_, small) = fonts.paragraph(&[span("a", 10.0)], flow(false), None).size();
        let (_, mixed) =
            fonts.paragraph(&[span("a", 10.0), span("b", 30.0)], flow(false), None).size();
        assert!(mixed > small * 2.0);
    }

    #[test]
    fn a_paragraph_is_drawn_where_it_is_put() {
        let mut fonts = Fonts::new();
        let mut canvas = Canvas::new(100, 40);
        canvas.clear(Color::BLACK);
        let paragraph = fonts.paragraph(&[span("Hello", 20.0)], flow(false), None);
        canvas.paragraph(&mut fonts, &paragraph, (50.0, 5.0));
        let left_half_lit = (0..50).any(|x| (0..40).any(|y| canvas.pixel(x, y).unwrap().red > 128));
        let right_half_lit =
            (50..100).any(|x| (0..40).any(|y| canvas.pixel(x, y).unwrap().red > 128));
        assert!(!left_half_lit && right_half_lit);
    }
}
