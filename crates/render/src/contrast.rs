//! Text for those who make it out less well: black or white, whichever
//! stands out more from what it is over, with a thin outline of the other.

use cosmic_text::LayoutRun;

use crate::{Canvas, Cells, Color, Rect};

/// How many places across and down a line's box what it is over is looked at
/// in.
const LOOKS: (u32, u32) = (24, 4);
/// What is lighter than this, of 1, black stands out from more than white
/// does (WCAG's contrast is then the same).
const MIDDLE: f32 = 0.179;
/// How many times as thick as the outline a letter is high, and the most the
/// outline is, in pixels.
const HEIGHTS: f32 = 24.0;
const THICKEST: f32 = 3.0;
/// How much more of a faint text there is: one that is greyed out is then
/// still told from the others.
const FULLER: f32 = 1.5;

/// The two colours a line of text is drawn in, and how thick the outline is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Contrast {
    letters: Color,
    outline: Color,
    reach: i32,
}

impl Contrast {
    /// For `run`, a line of text its buffer's top-left at `origin`, over what
    /// `canvas` has there; `own` is the colour it says it has, which a
    /// canvas with nothing there yet goes by.
    pub fn of(canvas: &Canvas, run: &LayoutRun<'_>, origin: (f32, f32), own: Color) -> Self {
        let size = run.glyphs.iter().map(|glyph| glyph.font_size).fold(0.0, f32::max);
        let left = run.glyphs.iter().map(|glyph| glyph.x).fold(f32::INFINITY, f32::min);
        let right = run.glyphs.iter().map(|glyph| glyph.x + glyph.w).fold(0.0, f32::max);
        let top = origin.1 + run.line_y - size * 0.75;
        let area = Rect::new(origin.0 + left, top, (right - left).max(0.0), size * 0.75);
        let on_light = canvas.is_light(area).unwrap_or(own.luma() < 0.5);
        let (letters, outline) =
            if on_light { (Color::BLACK, Color::WHITE) } else { (Color::WHITE, Color::BLACK) };
        let reach = (size / HEIGHTS).round().clamp(1.0, THICKEST) as i32;
        Self { letters, outline, reach }
    }

    /// What letters, and lines under them, that say they are `own` are.
    pub fn letters(self, own: Color) -> Color {
        fuller(self.letters, own)
    }

    /// The outline of letters that say they are `own`: its colour, and each
    /// place it is laid beside them.
    pub fn outline(self, own: Color) -> (Color, [(i32, i32); 8]) {
        let far = self.reach;
        // As far aslant as straight on.
        let near = (far as f32 * std::f32::consts::FRAC_1_SQRT_2).round() as i32;
        let places = [
            (-far, 0),
            (far, 0),
            (0, -far),
            (0, far),
            (-near, -near),
            (near, -near),
            (-near, near),
            (near, near),
        ];
        (fuller(self.outline, own), places)
    }
}

/// `color`, as much of it as there is of `own` and somewhat more.
fn fuller(color: Color, own: Color) -> Color {
    color.with_alpha((f32::from(own.alpha) * FULLER).min(255.0) as u8)
}

impl Canvas {
    /// Whether most of what is in `area` and the clip is so light that black
    /// is made out better on it than white; `None` where there is nothing.
    fn is_light(&self, area: Rect) -> Option<bool> {
        let Cells { x: left, y: top, width, height } =
            self.cells(area.intersection(&self.clip_rect()));
        let step = |count: u32, looks: u32| (count / looks).max(1) as usize;
        let (across, down) = (step(width, LOOKS.0), step(height, LOOKS.1));
        let (mut light, mut dark) = (0, 0);
        for y in (top..top + height).step_by(down) {
            for x in (left..left + width).step_by(across) {
                match self.pixel(x, y).filter(|color| color.alpha >= 0x80) {
                    Some(color) if luminance(color) > MIDDLE => light += 1,
                    Some(_) => dark += 1,
                    None => {}
                }
            }
        }
        (light + dark > 0).then_some(light > dark)
    }
}

/// How much light a colour gives, 0 to 1 (WCAG's relative luminance).
fn luminance(color: Color) -> f32 {
    let linear = |channel: u8| {
        let part = f32::from(channel) / 255.0;
        if part <= 0.040_45 { part / 12.92 } else { ((part + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * linear(color.red) + 0.7152 * linear(color.green) + 0.0722 * linear(color.blue)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Align, Face, Flow, FontWeight, Fonts, Span, SpanStyle, TextStyle};

    const GREY: Color = Color::rgb(0x88_88_88);

    fn written(ground: Color, ink: Color, contrast: bool) -> Canvas {
        let mut fonts = Fonts::new();
        fonts.set_high_contrast(contrast);
        let mut canvas = Canvas::new(160, 60);
        canvas.clear(ground);
        let style = TextStyle::new(30.0, FontWeight::Regular, ink);
        canvas.text(&mut fonts, "Hello", style, (20.0, 40.0), Align::Left);
        canvas
    }

    fn count(canvas: &Canvas, color: Color) -> usize {
        let wanted = [color.red, color.green, color.blue, 255];
        canvas.rgba().as_chunks::<4>().0.iter().filter(|pixel| **pixel == wanted).count()
    }

    #[test]
    fn grey_text_is_black_on_what_is_light_and_white_on_what_is_dark() {
        let (light, dark) = (Color::rgb(0xE8_E8_F0), Color::rgb(0x20_20_28));
        for (ground, letters, outline) in
            [(light, Color::BLACK, Color::WHITE), (dark, Color::WHITE, Color::BLACK)]
        {
            let plain = written(ground, GREY, false);
            assert_eq!((count(&plain, letters), count(&plain, outline)), (0, 0));
            let clear = written(ground, GREY, true);
            assert!(count(&clear, letters) > 100, "its letters");
            assert!(count(&clear, outline) > 40, "and what is around them");
        }
    }

    #[test]
    fn text_there_is_none_of_stays_unseen_and_a_faint_one_is_fainter_than_others() {
        let ground = Color::rgb(0xE8_E8_F0);
        let none = written(ground, Color::TRANSPARENT, true);
        assert_eq!(count(&none, ground), 160 * 60);
        let faint = written(ground, GREY.with_alpha(0x60), true);
        assert_eq!(count(&faint, Color::BLACK), 0);
        let darkest = faint.rgba().as_chunks::<4>().0.iter().map(|pixel| pixel[0]).min();
        assert!(darkest < Some(0x88), "{darkest:?}");
    }

    #[test]
    fn on_a_canvas_with_nothing_yet_it_is_what_it_was_nearer_to() {
        let light = written(Color::TRANSPARENT, Color::rgb(0xCC_CC_CC), true);
        assert!(count(&light, Color::WHITE) > 100);
        let dark = written(Color::TRANSPARENT, Color::rgb(0x44_44_44), true);
        assert!(count(&dark, Color::BLACK) > 100);
    }

    #[test]
    fn an_icon_is_drawn_as_it_was() {
        let icon = crate::icon_char("search").expect("an icon the fonts have").to_string();
        let drawn = [false, true].map(|contrast| {
            let mut fonts = Fonts::new();
            fonts.set_high_contrast(contrast);
            let mut canvas = Canvas::new(60, 60);
            canvas.clear(Color::WHITE);
            let style =
                SpanStyle { face: Face::Icons, ..SpanStyle::new(40.0, FontWeight::Regular, GREY) };
            let flow = Flow { align: Align::Left, wrap: false, breaks: false, ellipsis: false };
            let paragraph = fonts.paragraph(&[Span { text: &icon, style }], flow, None);
            canvas.paragraph(&mut fonts, &paragraph, (10.0, 5.0));
            canvas
        });
        assert!(count(&drawn[0], GREY) > 50);
        assert_eq!(drawn[0].rgba(), drawn[1].rgba());
    }
}
