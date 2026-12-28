//! Rich text: spans in their own sizes, weights and colors, laid out as
//! one block, wrapped at a width or cut with an ellipsis, aligned left,
//! centered or right. What an app's page writes.

use std::ops::Range;
use std::sync::Arc;

use cosmic_text::{
    Align as CosmicAlign, Attrs, Buffer, CacheKeyFlags, Ellipsize, EllipsizeHeightLimit, Family,
    LayoutRun, Metrics, Shaping, Wrap,
};

use crate::contrast::Contrast;
use crate::text::{FILLED_ICONS, ICONS, MONO, weight_of};
use crate::{Align, Canvas, Color, Corners, FontWeight, Fonts, Rect};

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
    /// Slanted: no face has an italic of its own.
    pub italic: bool,
    pub sizing: Sizing,
    pub face: Face,
}

/// Whether text is larger where the person asks for larger text
/// ([`Fonts::set_text_scale`]), or always its own size.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sizing {
    #[default]
    Asked,
    Fixed,
}

/// What a span is written in: the system's typeface, the one code is written
/// in, or an icon font, its text then the icons' characters
/// ([`crate::icon_char`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Face {
    #[default]
    Text,
    Mono,
    Icons,
    FilledIcons,
}

impl Face {
    /// Whether it is of letters.
    pub(crate) fn is_text(self) -> bool {
        matches!(self, Face::Text | Face::Mono)
    }

    /// How far its letters go up from the line they stand on, and down, in
    /// parts of its size, as the font says.
    fn reach(self) -> (f32, f32) {
        match self {
            Face::Mono => (0.984, 0.273),
            _ => (1.066, 0.3),
        }
    }
}

impl SpanStyle {
    /// As large `scale` times, if it is text that is to be; an icon as it
    /// is.
    #[must_use]
    pub fn scaled(self, scale: f32) -> Self {
        if self.sizing == Sizing::Fixed
            || !self.face.is_text()
            || (scale - 1.0).abs() < f32::EPSILON
        {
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
            italic: false,
            sizing: Sizing::default(),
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
    /// A word longer than a line, when wrapped, is broken onto the next,
    /// rather than past the width.
    pub breaks: bool,
    /// Cut with "…" where it overflows its width.
    pub ellipsis: bool,
}

/// What is behind some of a paragraph's spans, on every line they take: the
/// background of code, of a word found.
#[derive(Clone, Debug, PartialEq)]
pub struct Backing {
    pub spans: Range<usize>,
    /// The look of the text it is behind, which it is as high as.
    pub style: SpanStyle,
    pub color: Color,
    /// How round it is where it begins and where it ends.
    pub corners: Corners,
    /// How far it goes over the text and under it, in pixels.
    pub over: f32,
    pub under: f32,
}

/// Text laid out, ready to measure and draw.
pub struct Paragraph {
    pub(crate) buffer: Buffer,
    styles: Vec<SpanStyle>,
}

/// What a paragraph kept is of: its text, and all that says how it is laid
/// out, as bits.
pub(crate) type Key = (String, Vec<u32>);

/// The most paragraphs kept: several pages' texts.
const KEPT: usize = 1024;

fn key(spans: &[Span<'_>], flow: Flow, width: Option<f32>, scale: f32) -> Key {
    let text = spans.iter().map(|span| span.text).collect();
    let ways = u32::from(flow.wrap)
        | u32::from(flow.ellipsis) << 1
        | u32::from(flow.breaks) << 2
        | (flow.align as u32) << 3;
    let mut bits = vec![ways, width.map_or(u32::MAX, f32::to_bits), scale.to_bits()];
    for Span { text, style } in spans {
        let [red, green, blue, alpha] =
            [style.color.red, style.color.green, style.color.blue, style.color.alpha];
        let lines = u32::from(style.underline)
            | u32::from(style.line_through) << 1
            | u32::from(style.italic) << 16
            | (style.sizing as u32) << 17;
        bits.extend([
            text.len() as u32,
            style.size.to_bits(),
            style.line_height.to_bits(),
            style.letter_spacing.to_bits(),
            u32::from_be_bytes([red, green, blue, alpha]),
            lines | (style.weight as u32) << 2 | (style.face as u32) << 8,
        ]);
    }
    (text, bits)
}

impl Fonts {
    /// `spans` as [`Fonts::paragraph`] lays them out, the one laid out
    /// before when they are the same: shaping text is most of the work of
    /// drawing it, and a page draws the same text frame after frame.
    pub fn kept_paragraph(
        &mut self,
        spans: &[Span<'_>],
        flow: Flow,
        width: Option<f32>,
    ) -> Arc<Paragraph> {
        let key = key(spans, flow, width, self.text_scale);
        if let Some(kept) = self.kept.get(&key) {
            return Arc::clone(kept);
        }
        let laid_out = Arc::new(self.paragraph(spans, flow, width));
        if self.kept.len() >= KEPT {
            self.kept.clear();
        }
        self.kept.insert(key, Arc::clone(&laid_out));
        laid_out
    }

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
        let default = attrs_of(&first, 0);
        let buffer = self.with_more(|system| {
            let mut buffer = Buffer::new(system, metrics_of(&first));
            buffer.set_size(width, None);
            // As CSS wraps by default: between words only.
            buffer.set_wrap(if flow.wrap { Wrap::Word } else { Wrap::None });
            if flow.ellipsis {
                buffer.set_ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)));
            }
            let rich = spans
                .iter()
                .enumerate()
                .map(|(index, span)| (span.text, attrs_of(&span.style, index)));
            buffer.set_rich_text(rich, &default, Shaping::Advanced, Some(align_of(flow.align)));
            buffer.shape_until_scroll(system, false);
            if flow.wrap && flow.breaks && width.is_some_and(|width| overflows(&buffer, width)) {
                buffer.set_wrap(Wrap::WordOrGlyph);
                buffer.shape_until_scroll(system, false);
            }
            buffer
        });
        Paragraph { buffer, styles: spans.iter().map(|span| span.style).collect() }
    }
}

/// Whether a line of `buffer` is wider than `width`, by more than the hair
/// that sizes rounded for the layout differ by: a word that fits is never
/// broken for that.
fn overflows(buffer: &Buffer, width: f32) -> bool {
    buffer.layout_runs().any(|run| run.line_w > width * 1.01 + 0.5)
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
    /// What is behind a paragraph's spans, that paragraph's top-left at
    /// `origin`: to be drawn before it.
    pub fn backings(
        &mut self,
        fonts: &Fonts,
        paragraph: &Paragraph,
        backings: &[Backing],
        (left, top): (f32, f32),
    ) {
        for backing in backings {
            let style = backing.style.scaled(fonts.text_scale);
            let (ascent, descent) = style.face.reach();
            let parts: Vec<(f32, f32, f32)> = paragraph
                .buffer
                .layout_runs()
                .filter_map(|run| {
                    part_of(&run, &backing.spans).map(|(from, to)| (from, to, run.line_y))
                })
                .collect();
            for (at, (from, to, line)) in parts.iter().enumerate() {
                let above = top + line - ascent * style.size - backing.over;
                let below = top + line + descent * style.size + backing.under;
                let rect = Rect::new(left + from, above, to - from, below - above);
                let [top_left, top_right, bottom_right, bottom_left] = backing.corners.0;
                let first = |corner: f32| if at == 0 { corner } else { 0.0 };
                let last = |corner: f32| if at + 1 == parts.len() { corner } else { 0.0 };
                let corners =
                    [first(top_left), last(top_right), last(bottom_right), first(bottom_left)];
                self.fill(rect, Corners(corners), backing.color);
            }
        }
    }

    /// A paragraph, its top-left at `origin`.
    pub fn paragraph(&mut self, fonts: &mut Fonts, paragraph: &Paragraph, origin: (f32, f32)) {
        let look_of = |span: usize| {
            let style = paragraph.styles.get(span);
            style.map_or((Color::BLACK, Face::Text), |style| (style.color, style.face))
        };
        for run in paragraph.buffer.layout_runs() {
            let contrast = self.glyphs(fonts, &run, origin, look_of);
            self.decorations(&run, &paragraph.styles, origin, contrast);
        }
    }

    /// Underlines and lines through, under and across the glyphs of spans
    /// that ask for them, in the color those were drawn in.
    fn decorations(
        &mut self,
        run: &LayoutRun<'_>,
        styles: &[SpanStyle],
        (left, top): (f32, f32),
        contrast: Option<Contrast>,
    ) {
        for glyph in run.glyphs {
            let Some(style) = styles.get(glyph.metadata) else {
                continue;
            };
            let thickness = (style.size / 16.0).max(1.0);
            let baseline = top + run.line_y;
            let color = contrast.map_or(style.color, |contrast| contrast.letters(style.color));
            let mut line = |y: f32| {
                let rect = Rect::new(left + glyph.x, y, glyph.w, thickness);
                self.fill(rect, 0.0, color);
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

/// From where to where in a line `spans` are, if any of them is in it: not
/// the spaces it was wrapped after.
fn part_of(run: &LayoutRun<'_>, spans: &Range<usize>) -> Option<(f32, f32)> {
    let last =
        run.glyphs.iter().rposition(|glyph| run.text.get(glyph.start..glyph.end) != Some(" "));
    let glyphs = run.glyphs[..last.map_or(0, |last| last + 1)].iter();
    glyphs.filter(|glyph| spans.contains(&glyph.metadata)).fold(None, |part, glyph| {
        let (from, to) = part.unwrap_or((glyph.x, glyph.x));
        Some((from.min(glyph.x), to.max(glyph.x + glyph.w)))
    })
}

fn metrics_of(style: &SpanStyle) -> Metrics {
    Metrics::new(style.size.max(1.0), style.line_height.max(1.0))
}

fn attrs_of(style: &SpanStyle, span: usize) -> Attrs<'static> {
    let family = match style.face {
        Face::Text => Family::SansSerif,
        Face::Mono => Family::Name(MONO),
        Face::Icons => Family::Name(ICONS),
        Face::FilledIcons => Family::Name(FILLED_ICONS),
    };
    let slant = style.italic && style.face.is_text();
    let flags = if slant { CacheKeyFlags::FAKE_ITALIC } else { CacheKeyFlags::empty() };
    Attrs::new()
        .family(family)
        .cache_key_flags(flags)
        .weight(weight_of(style.weight))
        .metrics(metrics_of(style))
        .letter_spacing(em_of(style.letter_spacing, style))
        .metadata(span)
}

/// `pixels` as a share of `style`'s size: cosmic-text takes letter
/// spacing in ems, the span has it in pixels, as CSS does.
fn em_of(pixels: f32, style: &SpanStyle) -> f32 {
    pixels / style.size.max(1.0)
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
        Flow { align: Align::Left, wrap, breaks: false, ellipsis: false }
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
    fn letter_spacing_adds_its_pixels_after_each_letter_whatever_the_size() {
        let mut fonts = Fonts::new();
        for size in [11.0, 33.0] {
            let plain = [span("PICK", size)];
            let mut spaced = [span("PICK", size)];
            spaced[0].style.letter_spacing = 3.0;
            let (width, _) = fonts.paragraph(&plain, flow(false), None).size();
            let (wider, _) = fonts.paragraph(&spaced, flow(false), None).size();
            assert!((wider - width - 4.0 * 3.0).abs() < 1.0, "{size}: {width} then {wider}");
        }
    }

    #[test]
    fn a_word_longer_than_its_line_is_broken_only_when_asked() {
        let mut fonts = Fonts::new();
        let text = [span("64654545466465454546", 16.0)];
        let (wide, one_line) = fonts.paragraph(&text, flow(true), Some(80.0)).size();
        assert!(wide > 80.0, "past the line's end, as CSS has it by default");
        let breaks = Flow { breaks: true, ..flow(true) };
        let (narrow, lines) = fonts.paragraph(&text, breaks, Some(80.0)).size();
        assert!(narrow <= 80.0 && lines > one_line);
        let (_, kept) = fonts.paragraph(&text, breaks, Some(wide - 0.5)).size();
        assert!((kept - one_line).abs() < 0.01, "not for a hair");
    }

    #[test]
    fn the_same_text_is_laid_out_once_and_other_text_or_looks_again() {
        let mut fonts = Fonts::new();
        let first = fonts.kept_paragraph(&[span("one", 16.0)], flow(true), Some(80.0));
        let again = fonts.kept_paragraph(&[span("one", 16.0)], flow(true), Some(80.0));
        assert!(Arc::ptr_eq(&first, &again));
        let larger = fonts.kept_paragraph(&[span("one", 18.0)], flow(true), Some(80.0));
        assert!(larger.size().0 > first.size().0);
        fonts.set_text_scale(2.0);
        let scaled = fonts.kept_paragraph(&[span("one", 16.0)], flow(true), Some(80.0));
        assert!(scaled.size().0 > first.size().0);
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

    /// How wide `text` is with its look changed so.
    fn width(fonts: &mut Fonts, text: &str, look: impl Fn(&mut SpanStyle)) -> f32 {
        let mut text = [span(text, 20.0)];
        look(&mut text[0].style);
        fonts.paragraph(&text, flow(false), None).size().0
    }

    #[test]
    fn every_letter_of_code_is_as_wide_in_every_weight_and_none_is_missing() {
        let mut fonts = Fonts::new();
        for weight in
            [FontWeight::Regular, FontWeight::Medium, FontWeight::SemiBold, FontWeight::Bold]
        {
            let mono = |style: &mut SpanStyle| (style.face, style.weight) = (Face::Mono, weight);
            let ten = width(&mut fonts, "iiiiiiiiii", mono);
            for text in ["WWWWWWWWWW", "gʻoʻtaʼm->", "ўқғҳЖшыё=="] {
                assert!((width(&mut fonts, text, mono) - ten).abs() < 0.1, "{text} {weight:?}");
            }
        }
    }

    #[test]
    fn slanted_text_is_as_wide_and_leans_to_the_right_at_its_top() {
        let mut fonts = Fonts::new();
        let plain = width(&mut fonts, "llll", |_| {});
        assert_eq!(plain, width(&mut fonts, "llll", |style| style.italic = true));
        let mut middle = |italic: bool, rows: Range<u32>| {
            let mut canvas = Canvas::new(60, 60);
            canvas.clear(Color::BLACK);
            let mut text = [span("l", 40.0)];
            text[0].style.italic = italic;
            let laid_out = fonts.paragraph(&text, flow(false), None);
            canvas.paragraph(&mut fonts, &laid_out, (20.0, 0.0));
            let lit = |x: u32| rows.clone().any(|y| canvas.pixel(x, y).unwrap().red > 128);
            (0..60).filter(|x| lit(*x)).sum::<u32>() / (0..60).filter(|x| lit(*x)).count() as u32
        };
        assert_eq!(middle(false, 12..16), middle(false, 34..38));
        assert!(middle(true, 12..16) >= middle(true, 34..38) + 4);
    }

    #[test]
    fn what_is_behind_a_span_is_on_every_line_it_takes_round_at_its_ends_only() {
        let mut fonts = Fonts::new();
        let mut canvas = Canvas::new(130, 80);
        canvas.clear(Color::BLACK);
        let text = [span("one ", 20.0), span("two three four", 20.0), span(" five", 20.0)];
        let laid_out = fonts.paragraph(&text, flow(true), Some(100.0));
        let (red, clear) = (Color::rgb(0xFF_00_00), Color::rgb(0).with_alpha(0));
        let style = SpanStyle { color: clear, ..text[1].style };
        let corners = Corners::all(8.0);
        let backing = Backing { spans: 1..2, style, color: red, corners, over: 0.0, under: 0.0 };
        canvas.backings(&fonts, &laid_out, &[backing], (10.0, 0.0));
        let reds = |canvas: &Canvas, y: u32| {
            let red = (0..130).filter(|x| canvas.pixel(*x, y) == Some(red)).collect::<Vec<_>>();
            (red.first().copied(), red.last().copied())
        };
        let (first, second) = (reds(&canvas, 12), reds(&canvas, 37));
        assert!(first.0 > Some(40), "after the word before it: {first:?}");
        assert!(second.0 <= Some(11) && second.0.is_some(), "from the line's start: {second:?}");
        let last = (0..75).rev().find(|y| reds(&canvas, *y).0.is_some()).unwrap();
        assert!(reds(&canvas, last).1 < reds(&canvas, last - 10).1, "round where it ends");
        assert_eq!(reds(&canvas, 26).0, reds(&canvas, 37).0, "and square where it was wrapped");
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
