//! Text in the system's typeface, Inter, shaped (kerning, ligatures) and
//! drawn on a canvas.

use std::collections::HashMap;
use std::sync::Arc;

use cosmic_text::fontdb::{Database, Language, Source};
use cosmic_text::{
    Attrs, Buffer, Family, FontSystem, LayoutRun, Metrics, Shaping, SwashCache, SwashContent,
    Weight,
};

use crate::blend::{Mask, blend_mask};
use crate::contrast::Contrast;
use crate::{Canvas, Color, Face, icons};

const INTER_REGULAR: &[u8] = include_bytes!("../fonts/Inter-Regular.ttf");
const INTER_MEDIUM: &[u8] = include_bytes!("../fonts/Inter-Medium.ttf");
const INTER_SEMIBOLD: &[u8] = include_bytes!("../fonts/Inter-SemiBold.ttf");

/// The icon fonts' family names, as the system knows them.
pub(crate) const ICONS: &str = "Bek Icons";
pub(crate) const FILLED_ICONS: &str = "Bek Icons Filled";

/// The typeface's weights the system writes in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FontWeight {
    Regular,
    Medium,
    SemiBold,
}

/// Where a line of text stands against the x it is drawn at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// How a line of text looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    /// The font's size, in pixels.
    pub size: f32,
    pub weight: FontWeight,
    pub color: Color,
}

impl TextStyle {
    #[must_use]
    pub fn new(size: f32, weight: FontWeight, color: Color) -> Self {
        Self { size, weight, color }
    }
}

/// The typeface loaded, and the glyphs drawn so far.
pub struct Fonts {
    pub(crate) system: FontSystem,
    glyphs: SwashCache,
    /// How much larger a page's text is drawn than its CSS says, as a
    /// phone's font size setting makes it: 1 for as it says. Icons stay.
    pub(crate) text_scale: f32,
    /// Whether all text is black or white with an outline of the other.
    high_contrast: bool,
    /// The paragraphs laid out lately, by what they are of.
    pub(crate) kept: HashMap<crate::paragraph::Key, Arc<crate::Paragraph>>,
    /// The lines shaped lately: a screen's are the same frame after frame,
    /// and one with a shadow is drawn several times in one.
    lines: HashMap<Line, Arc<Buffer>>,
}

/// A line of text, its size as bits, and its weight.
type Line = (String, u32, FontWeight);

/// The most lines kept: several screens'.
const LINES: usize = 512;

impl Default for Fonts {
    fn default() -> Self {
        Self::new()
    }
}

impl Fonts {
    /// Inter, from the fonts built into the program; no fonts of the
    /// system are read.
    #[must_use]
    pub fn new() -> Self {
        let mut database = Database::new();
        for data in [INTER_REGULAR, INTER_MEDIUM, INTER_SEMIBOLD] {
            database.load_font_source(Source::Binary(Arc::new(data)));
        }
        database.set_sans_serif_family("Inter");
        // The two icon fonts share one family name; each is given its own,
        // so that a span can ask for either.
        for (data, family) in [(icons::OUTLINED, ICONS), (icons::FILLED, FILLED_ICONS)] {
            for id in database.load_font_source(Source::Binary(Arc::new(data))) {
                let Some(mut face) = database.face(id).cloned() else {
                    continue;
                };
                database.remove_face(id);
                face.families = vec![(family.to_owned(), Language::English_UnitedStates)];
                database.push_face_info(face);
            }
        }
        let system = FontSystem::new_with_locale_and_db("en-US".to_owned(), database);
        Self {
            system,
            glyphs: SwashCache::new(),
            text_scale: 1.0,
            high_contrast: false,
            kept: HashMap::new(),
            lines: HashMap::new(),
        }
    }

    /// A page's text drawn `scale` times as large as its CSS says (its
    /// lines' height and its letters' spacing too); its icons as they are.
    pub fn set_text_scale(&mut self, scale: f32) {
        self.text_scale = if scale.is_finite() { scale.clamp(0.5, 3.0) } else { 1.0 };
    }

    /// How much larger a page's text is drawn than its CSS says.
    #[must_use]
    pub fn text_scale(&self) -> f32 {
        self.text_scale
    }

    /// All text, whatever its colour, drawn in black or white, whichever is
    /// made out better on what it is over, with a thin outline of the
    /// other; icons as they are.
    pub fn set_high_contrast(&mut self, on: bool) {
        self.high_contrast = on;
    }

    /// Whether text is drawn so.
    #[must_use]
    pub fn high_contrast(&self) -> bool {
        self.high_contrast
    }

    /// How wide `text` is in `style`, in pixels.
    pub fn width(&mut self, text: &str, style: TextStyle) -> f32 {
        let buffer = self.shaped(text, style);
        buffer.layout_runs().map(|run| run.line_w).fold(0.0, f32::max)
    }

    /// `text` as it fits `width` in `style`: whole, or cut with an ellipsis.
    pub fn fitted(&mut self, text: &str, style: TextStyle, width: f32) -> String {
        if self.width(text, style) <= width {
            return text.to_owned();
        }
        let mut ends: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
        while let Some(end) = ends.pop() {
            let cut = format!("{}…", text[..end].trim_end());
            if self.width(&cut, style) <= width {
                return cut;
            }
        }
        "…".to_owned()
    }

    /// `text` as one line in `style`, whatever its color.
    fn shaped(&mut self, text: &str, style: TextStyle) -> Arc<Buffer> {
        let line = (text.to_owned(), style.size.to_bits(), style.weight);
        if let Some(shaped) = self.lines.get(&line) {
            return Arc::clone(shaped);
        }
        let metrics = Metrics::new(style.size, style.size * 1.25);
        let mut buffer = Buffer::new(&mut self.system, metrics);
        buffer.set_size(None, None);
        let attrs = Attrs::new().family(Family::SansSerif).weight(weight_of(style.weight));
        buffer.set_text(text, &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.system, false);
        if self.lines.len() >= LINES {
            self.lines.clear();
        }
        let shaped = Arc::new(buffer);
        self.lines.insert(line, Arc::clone(&shaped));
        shaped
    }
}

pub(crate) fn weight_of(weight: FontWeight) -> Weight {
    match weight {
        FontWeight::Regular => Weight::NORMAL,
        FontWeight::Medium => Weight::MEDIUM,
        FontWeight::SemiBold => Weight::SEMIBOLD,
    }
}

impl Canvas {
    /// A line of text, its baseline at `baseline`, standing against `x` as
    /// `align` says.
    pub fn text(
        &mut self,
        fonts: &mut Fonts,
        text: &str,
        style: TextStyle,
        (x, baseline): (f32, f32),
        align: Align,
    ) {
        let buffer = fonts.shaped(text, style);
        for run in buffer.layout_runs() {
            let left = match align {
                Align::Left => x,
                Align::Center => x - run.line_w / 2.0,
                Align::Right => x - run.line_w,
            };
            let top = baseline - run.line_y;
            self.glyphs(fonts, &run, (left, top), |_| (style.color, Face::Text));
        }
    }

    /// A laid-out line's glyphs, the line's buffer's top-left at `origin`,
    /// each in the color and the face `look_of` gives its span. What its
    /// text was drawn in instead, when that is black or white.
    pub(crate) fn glyphs(
        &mut self,
        fonts: &mut Fonts,
        run: &LayoutRun<'_>,
        origin: (f32, f32),
        look_of: impl Fn(usize) -> (Color, Face),
    ) -> Option<Contrast> {
        let first = run.glyphs.iter().map(|glyph| look_of(glyph.metadata));
        let first = first.filter(|(_, face)| *face == Face::Text).map(|(color, _)| color).next();
        let contrast = first
            .filter(|_| fonts.high_contrast)
            .map(|color| Contrast::of(self, run, origin, color));
        if let Some(contrast) = contrast {
            // Around all of them first: no letter's is over the one beside it.
            self.each_glyph(fonts, run, origin, |canvas, mask, (left, top), span| {
                let (own, face) = look_of(span);
                if face == Face::Text {
                    let (color, places) = contrast.outline(own);
                    for (dx, dy) in places {
                        blend_mask(canvas, mask, left + dx, top + dy, color);
                    }
                }
            });
        }
        self.each_glyph(fonts, run, origin, |canvas, mask, (left, top), span| {
            let (own, face) = look_of(span);
            let contrast = contrast.filter(|_| face == Face::Text);
            let color = contrast.map_or(own, |contrast| contrast.letters(own));
            blend_mask(canvas, mask, left, top, color);
        });
        contrast
    }

    /// `draw` done with each glyph of a line as it is laid over the canvas:
    /// its mask, where that is, and the span it is of.
    fn each_glyph(
        &mut self,
        fonts: &mut Fonts,
        run: &LayoutRun<'_>,
        origin: (f32, f32),
        mut draw: impl FnMut(&mut Self, &Mask<'_>, (i32, i32), usize),
    ) {
        for glyph in run.glyphs {
            let physical = glyph.physical(origin, 1.0);
            let Some(image) = fonts.glyphs.get_image(&mut fonts.system, physical.cache_key) else {
                continue;
            };
            if image.content != SwashContent::Mask {
                continue;
            }
            let placement = image.placement;
            let mask = Mask { data: &image.data, width: placement.width, height: placement.height };
            let left = physical.x + placement.left;
            let top = run.line_y as i32 + physical.y - placement.top;
            draw(self, &mask, (left, top), glyph.metadata);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style() -> TextStyle {
        TextStyle::new(20.0, FontWeight::Regular, Color::WHITE)
    }

    #[test]
    fn longer_text_is_wider() {
        let mut fonts = Fonts::new();
        let short = fonts.width("Bek", style());
        let long = fonts.width("Bek phone", style());
        assert!(short > 10.0);
        assert!(long > short);
    }

    #[test]
    fn text_too_wide_is_cut_with_an_ellipsis() {
        let mut fonts = Fonts::new();
        let fitted = fonts.fitted("A rather long name for an app", style(), 80.0);
        assert!(fitted.ends_with('…'));
        assert!(fonts.width(&fitted, style()) <= 80.0);
        assert_eq!(fonts.fitted("Clock", style(), 200.0), "Clock");
    }

    #[test]
    fn drawn_text_marks_the_canvas_around_its_baseline() {
        let mut fonts = Fonts::new();
        let mut canvas = Canvas::new(120, 40);
        canvas.clear(Color::BLACK);
        canvas.text(&mut fonts, "Hello", style(), (10.0, 30.0), Align::Left);
        let lit = canvas.rgba().as_chunks::<4>().0.iter().filter(|pixel| pixel[0] > 128).count();
        assert!(lit > 50, "{lit} pixels lit");
    }
}
