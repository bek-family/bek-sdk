//! Text of a page as `render` lays it out: bek-host's paragraphs turned into
//! rich text, and measured for its layout. Text set in the icon font
//! (`font-family: icons`) is icons by their names, drawn from Material
//! Symbols.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use bek_dom::layout::{self, Paragraph};
use bek_dom::style::IconFont;
use render::{Align, Backing, Corners, Face, Flow, FontWeight, Fonts, Sizing, Span, SpanStyle};

use crate::color;

/// How much wider than its box, in px, a text is let be: a box as wide as its
/// text comes back a hair narrower from the paddings added to it and taken
/// off again, and the text is no less one line for it.
const SLACK: f32 = 0.05;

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

    fn laid_out(
        &self,
        paragraph: &Paragraph,
        flow: Flow,
        width: Option<f32>,
    ) -> Arc<render::Paragraph> {
        let rich = Rich::of(paragraph);
        let width = width.map(|width| width + SLACK);
        self.fonts.borrow_mut().kept_paragraph(&rich.spans(), flow, width)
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
        let flow = Flow { wrap: true, breaks: false, ..flow_of(paragraph) };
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
    Flow { align, wrap: paragraph.wrap, breaks: paragraph.breaks, ellipsis: paragraph.ellipsis }
}

/// A page's paragraph as rich text: each run's text and look.
pub struct Rich<'a> {
    texts: Vec<Cow<'a, str>>,
    styles: Vec<SpanStyle>,
}

impl<'a> Rich<'a> {
    pub fn of(paragraph: &'a Paragraph) -> Self {
        let texts = paragraph.runs.iter().map(|run| text_of(&run.text, run.font.icons)).collect();
        let styles = paragraph.runs.iter().map(|run| style_of(&run.font)).collect();
        Self { texts, styles }
    }

    pub fn spans(&self) -> Vec<Span<'_>> {
        self.texts.iter().zip(&self.styles).map(|(text, &style)| Span { text, style }).collect()
    }

    /// The spans as large as the screen draws them, `scale` of its pixels
    /// a pixel of the page's.
    pub fn spans_at(&self, scale: f32) -> Vec<Span<'_>> {
        let spans = self.texts.iter().zip(&self.styles);
        spans.map(|(text, &style)| Span { text, style: at_scale(style, scale) }).collect()
    }
}

/// A run's text as it is drawn: in the icon font, each word an icon's
/// name, the icon's glyph; a name the font has not is kept as it is.
fn text_of(text: &str, icons: IconFont) -> Cow<'_, str> {
    if icons == IconFont::None {
        return Cow::Borrowed(text);
    }
    let glyph = |name: &str| render::icon_char(name).map_or_else(|| name.to_owned(), String::from);
    Cow::Owned(text.split_whitespace().map(glyph).collect())
}

/// What is behind a paragraph's spans, `scale` of the screen's pixels a pixel
/// of the page's: its inline elements' backgrounds, round where they begin
/// and end.
pub fn backings_of(paragraph: &Paragraph, scale: f32) -> Vec<Backing> {
    let backing = |of: &layout::InlineBox| {
        let [left, right] = [of.begins, of.ends].map(|round| if round { scale } else { 0.0 });
        let [top_left, top_right, bottom_right, bottom_left] = of.radius;
        Backing {
            spans: of.runs.clone(),
            style: at_scale(style_of(&of.font), scale),
            color: color::of(of.background),
            corners: Corners([
                top_left * left,
                top_right * right,
                bottom_right * right,
                bottom_left * left,
            ]),
            over: of.over * scale,
            under: of.under * scale,
        }
    };
    paragraph.boxes.iter().map(backing).collect()
}

/// A run's font as a span's look. The system's typeface has no italic: it is
/// drawn slanted.
pub fn style_of(font: &layout::Font) -> SpanStyle {
    SpanStyle {
        size: font.size,
        sizing: if font.fixed { Sizing::Fixed } else { Sizing::Asked },
        line_height: font.line.max(font.size),
        weight: FontWeight::of_css(font.weight),
        color: color::of(font.color),
        letter_spacing: font.letter_spacing,
        underline: font.decoration & bek_dom::style::UNDERLINE != 0,
        line_through: font.decoration & bek_dom::style::LINE_THROUGH != 0,
        italic: font.italic,
        face: match font.icons {
            IconFont::None if font.mono => Face::Mono,
            IconFont::None => Face::Text,
            IconFont::Outlined => Face::Icons,
            IconFont::Filled => Face::FilledIcons,
        },
    }
}

/// A run's look as large as the screen draws it: its text and its icons,
/// both, `scale` times.
#[must_use]
pub fn at_scale(style: SpanStyle, scale: f32) -> SpanStyle {
    if (scale - 1.0).abs() < f32::EPSILON {
        return style;
    }
    SpanStyle {
        size: style.size * scale,
        line_height: style.line_height * scale,
        letter_spacing: style.letter_spacing * scale,
        ..style
    }
}

/// A placeholder's look: the field's own, faded.
pub fn faded(style: SpanStyle) -> SpanStyle {
    SpanStyle { color: style.color.with_alpha(style.color.alpha / 2), ..style }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_in_the_icon_font_is_its_icons_glyphs() {
        let wifi = render::icon_char("wifi").unwrap();
        assert_eq!(text_of(" wifi ", IconFont::Outlined), wifi.to_string());
        assert_eq!(text_of("wifi", IconFont::None), "wifi");
        assert_eq!(text_of("no-such-icon", IconFont::Filled), "no-such-icon");
    }

    #[test]
    fn text_told_not_to_adjust_keeps_its_size_as_the_persons_text_grows() {
        let mut page = bek_dom::Document::new();
        let markup = "<b id='grows'>Salom 12</b><b id='stays'>Salom 12</b>\
                      <b id='within'><i>Salom</i> 12</b>";
        page.set_markup(bek_dom::ROOT, markup).unwrap().unwrap();
        let sheet = "b { display: block; float: left; clear: left; font-size: 20px } \
                     i { font-style: normal } \
                     #stays { text-size-adjust: none } #within { -webkit-text-size-adjust: none }";
        page.add_stylesheet(sheet).unwrap();
        let mut fonts = Fonts::new();
        let env = bek_dom::css::Env::default();
        let mut sizes = |scale: f32| {
            fonts.set_text_scale(scale);
            page.fonts_changed();
            let layout = page.layout(&env, &Measure::new(&mut fonts), &|_| None).clone();
            ["grows", "stays", "within"].map(|id| {
                let rect = layout.rect_of(page.element_by_id(id).unwrap()).unwrap();
                (rect.w, rect.h)
            })
        };
        let [grown, stayed, within] = sizes(1.5);
        let as_made = sizes(1.0);
        assert_eq!([stayed, within], [as_made[1], as_made[2]], "what is in it too");
        assert!(grown.0 > as_made[0].0 * 1.4 && grown.1 > as_made[0].1 * 1.4);
    }

    #[test]
    fn words_in_a_box_of_their_own_width_stay_on_one_line() {
        let mut fonts = Fonts::new();
        let font = layout::Font {
            size: 15.0,
            fixed: false,
            weight: 600,
            italic: false,
            mono: false,
            icons: IconFont::None,
            color: bek_dom::values::Color::BLACK,
            decoration: 0,
            letter_spacing: 0.0,
            line: 20.0,
            background: bek_dom::values::Color::TRANSPARENT,
        };
        let run = layout::Run { text: "Bekor qilish".to_owned(), font, node: 0 };
        let words = Paragraph {
            runs: vec![run],
            boxes: Vec::new(),
            align: layout::Align::Left,
            wrap: true,
            breaks: false,
            line_height: 20.0,
            ellipsis: false,
        };
        let measure = Measure::new(&mut fonts);
        let (width, height) = layout::Fonts::measure(&measure, &words, None);
        // The box's paddings, added and taken off, leave it a hair less.
        let within = layout::Fonts::measure(&measure, &words, Some(width - 0.01));
        assert_eq!(within.1, height);
    }
}
