//! Icons by name, from Material Symbols Rounded: outlined or filled, any
//! size, in any color.

use std::collections::HashMap;
use std::sync::OnceLock;

use swash::FontRef;
use swash::scale::image::{Content, Image};
use swash::scale::{Render, ScaleContext, Source};
use swash::zeno::Format;

use crate::blend::{Mask, blend_mask};
use crate::{Canvas, Color};

/// Each icon's name and code point, a line each: `wifi e63e`.
const NAMES: &str = include_str!("../fonts/icons.names");
pub(crate) const OUTLINED: &[u8] = include_bytes!("../fonts/icons.ttf");
pub(crate) const FILLED: &[u8] = include_bytes!("../fonts/icons-fill.ttf");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IconStyle {
    Outlined,
    Filled,
}

/// The icon fonts, and the icons drawn so far at each size.
pub struct Icons {
    codes: HashMap<&'static str, char>,
    context: ScaleContext,
    drawn: HashMap<(char, IconStyle, u32), Option<Image>>,
}

impl Default for Icons {
    fn default() -> Self {
        Self::new()
    }
}

impl Icons {
    #[must_use]
    pub fn new() -> Self {
        Self { codes: parse_names(NAMES), context: ScaleContext::new(), drawn: HashMap::new() }
    }

    /// Whether there is an icon of this name.
    #[must_use]
    pub fn has(&self, name: &str) -> bool {
        self.codes.contains_key(name)
    }

    /// The icon, `size` pixels across, rendered once and kept.
    fn image(&mut self, code: char, style: IconStyle, size: f32) -> Option<&Image> {
        let key = (code, style, size.round() as u32);
        let context = &mut self.context;
        self.drawn.entry(key).or_insert_with(|| render(context, code, style, key.2 as f32)).as_ref()
    }
}

fn render(context: &mut ScaleContext, code: char, style: IconStyle, size: f32) -> Option<Image> {
    let data = match style {
        IconStyle::Outlined => OUTLINED,
        IconStyle::Filled => FILLED,
    };
    let font = FontRef::from_index(data, 0)?;
    let glyph = font.charmap().map(code);
    let mut scaler = context.builder(font).size(size).hint(false).build();
    Render::new(&[Source::Outline]).format(Format::Alpha).render(&mut scaler, glyph)
}

/// The character an icon is in the icon fonts, by its name: to write it
/// in a line of text.
#[must_use]
pub fn icon_char(name: &str) -> Option<char> {
    static CODES: OnceLock<HashMap<&'static str, char>> = OnceLock::new();
    CODES.get_or_init(|| parse_names(NAMES)).get(name).copied()
}

/// The names file's lines, `name hexadecimal-code`; others are skipped.
fn parse_names(text: &'static str) -> HashMap<&'static str, char> {
    text.lines()
        .filter_map(|line| {
            let (name, code) = line.split_once(' ')?;
            let code = char::from_u32(u32::from_str_radix(code.trim(), 16).ok()?)?;
            Some((name, code))
        })
        .collect()
}

/// An icon to draw: which, how, how large and in what color.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Icon<'a> {
    pub name: &'a str,
    pub style: IconStyle,
    /// Its size across, in pixels.
    pub size: f32,
    pub color: Color,
}

impl<'a> Icon<'a> {
    #[must_use]
    pub fn filled(name: &'a str, size: f32, color: Color) -> Self {
        Self { name, style: IconStyle::Filled, size, color }
    }

    #[must_use]
    pub fn outlined(name: &'a str, size: f32, color: Color) -> Self {
        Self { name, style: IconStyle::Outlined, size, color }
    }
}

impl Canvas {
    /// The icon, its middle at `center`. False when there is no icon of
    /// that name.
    pub fn icon(&mut self, icons: &mut Icons, icon: Icon<'_>, center: (f32, f32)) -> bool {
        let Some(&code) = icons.codes.get(icon.name) else {
            return false;
        };
        let Some(image) = icons.image(code, icon.style, icon.size) else {
            return false;
        };
        if image.content != Content::Mask {
            return false;
        }
        // The glyphs fill an em square that sits on the baseline.
        let origin_x = (center.0 - icon.size / 2.0).round() as i32;
        let baseline = (center.1 + icon.size / 2.0).round() as i32;
        let placement = image.placement;
        let mask = Mask { data: &image.data, width: placement.width, height: placement.height };
        let (left, top) = (origin_x + placement.left, baseline - placement.top);
        blend_mask(self, &mask, left, top, icon.color);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_read_with_their_code_points() {
        let codes = parse_names("wifi e63e\nnot a line\nadd e145\n");
        assert_eq!(codes.get("wifi"), Some(&'\u{e63e}'));
        assert_eq!(codes.len(), 2);
    }

    #[test]
    fn a_known_icon_is_drawn_and_an_unknown_one_is_not() {
        let mut icons = Icons::new();
        let mut canvas = Canvas::new(48, 48);
        canvas.clear(Color::BLACK);
        let center = (24.0, 24.0);
        assert!(canvas.icon(&mut icons, Icon::filled("wifi", 40.0, Color::WHITE), center));
        let unknown = Icon::filled("no-such-icon", 40.0, Color::WHITE);
        assert!(!canvas.icon(&mut icons, unknown, center));
        let lit = canvas.rgba().as_chunks::<4>().0.iter().filter(|pixel| pixel[0] > 128).count();
        assert!(lit > 100, "{lit} pixels lit");
    }
    #[test]
    fn a_filled_icon_has_no_line_where_its_outlines_met() {
        let mut icons = Icons::new();
        let mut canvas = Canvas::new(96, 96);
        canvas.clear(Color::BLACK);
        assert!(canvas.icon(&mut icons, Icon::filled("send", 96.0, Color::WHITE), (48.0, 48.0)));
        let pixels = canvas.rgba().as_chunks::<4>().0;
        for x in 30..60 {
            // From above the notch at its back down to its point.
            let y = 28 + (x - 20) * 20 / 47;
            let least = (y - 1..=y + 1).map(|y| pixels[y * 96 + x][0]).min();
            assert_eq!(least, Some(255), "a line at {x}, {y}");
        }
    }
}
