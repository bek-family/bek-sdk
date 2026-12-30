//! A page's display list drawn on the canvas: bek-host decides what to draw
//! where; this turns each item into `render`'s shapes, text and pictures.

use std::time::Instant;

use bek_dom::layout;
use bek_dom::paint::Item;
use bek_dom::style::{self as css, BorderStyle, ObjectFit};
use bek_dom::svg::{Shape, Step};
use bek_dom::values as css_color;
use render::{Canvas, Cells, Color, Corners, Fonts, Gradient, Ground, Outline, Pen, Rect, Shadow};

use crate::edit::Editor;
use crate::images::Images;
use crate::layers::{Layer, Layers, Waiting};
use crate::{color, controls, text};

/// What a page is drawn with, where on the canvas its top-left is, and how
/// many of the canvas's pixels a pixel of the page's is.
pub struct Painter<'a> {
    pub canvas: &'a mut Canvas,
    pub fonts: &'a mut Fonts,
    pub images: &'a Images,
    /// What it draws on canvases of their own, as it was drawn last.
    pub layers: &'a mut Layers,
    pub origin: (f32, f32),
    pub scale: f32,
    /// The field in focus's caret and selection, and the time they are
    /// drawn at: none, and fields show their text only.
    pub editor: Option<(&'a mut Editor, Instant)>,
    /// What is yet to be laid on the canvas, at once, before anything else
    /// is drawn: a canvas under all of it, as far as a place, and layers.
    pub under: Option<(&'a Ground, Cells)>,
    pub waiting: Vec<Waiting>,
}

impl Painter<'_> {
    /// What of `items`, each with how far it reaches, is within the clip in
    /// force: the rest would draw nothing.
    pub fn items<'i>(&mut self, items: impl Iterator<Item = (&'i Item, &'i Rect)>) {
        let mut hidden = 0;
        for (item, reach) in items {
            let seen = !reach.intersection(&self.canvas.clip_rect()).is_empty();
            match item {
                Item::Clip(_) if hidden > 0 || !seen => hidden += 1,
                Item::Unclip if hidden > 0 => hidden -= 1,
                Item::Unclip => self.item(item),
                _ if hidden > 0 || !seen => {}
                _ => self.item(item),
            }
        }
        self.lay_waiting();
    }

    /// One item of the display list.
    fn item(&mut self, item: &Item) {
        if !matches!(item, Item::Clip(_) | Item::Unclip | Item::Layer { .. }) {
            self.lay_waiting();
        }
        match item {
            Item::Clip(rect) => self.canvas.push_clip(self.place(rect)),
            Item::Unclip => self.canvas.pop_clip(),
            Item::Shadow { rect, radius, shadow } => self.shadow(rect, *radius, shadow),
            Item::Fill { rect, radius, color } => {
                self.canvas.fill(self.place(rect), self.corners(*radius), color::of(*color));
            }
            Item::Gradient { rect, radius, gradient } => {
                let gradient = gradient_of(gradient);
                self.canvas.fill_gradient(self.place(rect), self.corners(*radius), &gradient);
            }
            Item::Border { rect, radius, widths, colors, style } => {
                let widths = widths.map(|width| self.px(width));
                self.border(self.place(rect), *radius, (widths, *colors), *style);
            }
            Item::Text { rect, paragraph } => self.text(rect, paragraph),
            Item::Image { rect, handle, opacity, fit, radius } => {
                self.image(rect, *handle, (*opacity, *fit), *radius);
            }
            Item::Shape { rect, shape } => self.shape(rect, shape),
            Item::Layer { .. } => {
                if let Some(layer) = Layer::of(item) {
                    self.layer(&layer);
                }
            }
            control => controls::draw(self, control),
        }
    }

    /// A page box at its place on the canvas, as large as the canvas
    /// draws it.
    pub fn place(&self, rect: &layout::Rect) -> Rect {
        let (x, y) = (self.origin.0 + rect.x * self.scale, self.origin.1 + rect.y * self.scale);
        Rect::new(settled(x), settled(y), rect.w * self.scale, rect.h * self.scale)
    }

    /// A length of the page's, in the canvas's pixels.
    pub fn px(&self, length: f32) -> f32 {
        length * self.scale
    }

    /// A box's corners' radii, in the canvas's pixels.
    fn corners(&self, radius: [f32; 4]) -> Corners {
        Corners(radius.map(|corner| self.px(corner)))
    }

    /// A run's look, as large as the canvas draws it.
    pub fn style(&self, font: &layout::Font) -> render::SpanStyle {
        text::at_scale(text::style_of(font), self.scale)
    }

    fn shadow(&mut self, rect: &layout::Rect, radius: [f32; 4], shadow: &css::Shadow) {
        // A shadow inside its box (`inset`) is not drawn.
        if shadow.inset {
            return;
        }
        let shadow = Shadow {
            offset: (self.px(shadow.x), self.px(shadow.y)),
            blur: self.px(shadow.blur),
            spread: self.px(shadow.spread),
            color: shadow.color.map_or(Color::BLACK, color::of),
        };
        self.canvas.shadow(self.place(rect), self.corners(radius), shadow);
    }

    /// A shape of a drawing whose box is `rect`, within it.
    fn shape(&mut self, rect: &layout::Rect, shape: &Shape) {
        let place = self.place(rect);
        let at = |(x, y): (f32, f32)| (place.x + x * self.scale, place.y + y * self.scale);
        let mut outline = Outline::default();
        for step in &shape.outline {
            match *step {
                Step::Move(to) => outline.move_to(at(to)),
                Step::Line(to) => outline.line_to(at(to)),
                Step::Curve(a, b, to) => outline.curve_to(at(a), at(b), at(to)),
                Step::Close => outline.close(),
            }
        }
        let pen = shape.stroke.map(|stroke| Pen {
            width: self.px(stroke.width),
            round: stroke.round,
            color: color::of(stroke.color),
        });
        self.canvas.push_clip(place);
        self.canvas.draw_outline(outline, shape.fill.map(color::of), pen);
        self.canvas.pop_clip();
    }

    /// A border: one ring when its sides are alike, else each side a bar.
    fn border(
        &mut self,
        rect: Rect,
        radius: [f32; 4],
        (widths, colors): ([f32; 4], [css_color::Color; 4]),
        style: BorderStyle,
    ) {
        if matches!(style, BorderStyle::None | BorderStyle::Hidden) {
            return;
        }
        let [top, right, bottom, left] = widths;
        if widths.iter().all(|&width| (width - top).abs() < f32::EPSILON)
            && colors.iter().all(|c| *c == colors[0])
        {
            self.canvas.stroke_inside(rect, self.corners(radius), top, color::of(colors[0]));
            return;
        }
        let sides = [
            Rect::new(rect.x, rect.y, rect.width, top),
            Rect::new(rect.right() - right, rect.y, right, rect.height),
            Rect::new(rect.x, rect.bottom() - bottom, rect.width, bottom),
            Rect::new(rect.x, rect.y, left, rect.height),
        ];
        for (side, side_color) in sides.into_iter().zip(colors) {
            self.canvas.fill(side, 0.0, color::of(side_color));
        }
    }

    fn text(&mut self, rect: &layout::Rect, paragraph: &layout::Paragraph) {
        let rich = text::Rich::of(paragraph);
        // Layout gave the box the width the text measured; a pixel more keeps
        // rounding from wrapping its last word.
        let width = Some(self.px(rect.w + 1.0));
        let spans = rich.spans_at(self.scale);
        let laid_out = self.fonts.kept_paragraph(&spans, text::flow_of(paragraph), width);
        let place = self.place(rect);
        let backings = text::backings_of(paragraph, self.scale);
        self.canvas.backings(self.fonts, &laid_out, &backings, (place.x, place.y));
        self.canvas.paragraph(self.fonts, &laid_out, (place.x, place.y));
    }

    /// A picture in its box, as `object-fit` says: stretched, inside it,
    /// covering it, or at its own size; within its box's rounded corners.
    fn image(
        &mut self,
        rect: &layout::Rect,
        handle: u32,
        (opacity, fit): (f32, ObjectFit),
        radius: [f32; 4],
    ) {
        let Some(bitmap) = self.images.get(handle) else {
            return;
        };
        let place = self.place(rect);
        let natural = (bitmap.width() as f32, bitmap.height() as f32);
        let target = fitted(place, natural, fit);
        if radius.iter().all(|corner| *corner <= 0.0) {
            self.canvas.push_clip(place);
        } else {
            self.canvas.push_clip_rounded(place, self.corners(radius));
        }
        self.canvas.draw_bitmap(bitmap, target, opacity);
        self.canvas.pop_clip();
    }
}

/// A place on the canvas to the 64th of a pixel: its numbers are rounded
/// otherwise as the page scrolls, and what is half a pixel down would be
/// drawn now on one row and now on the next.
fn settled(at: f32) -> f32 {
    const PARTS: f32 = 64.0;
    (at * PARTS).round() / PARTS
}

/// Where a picture of `natural` size goes in `rect`, as `fit` says.
pub fn fitted(rect: Rect, (width, height): (f32, f32), fit: ObjectFit) -> Rect {
    let contain = (rect.width / width).min(rect.height / height);
    let scale = match fit {
        ObjectFit::Fill => return rect,
        ObjectFit::Contain => contain,
        ObjectFit::Cover => (rect.width / width).max(rect.height / height),
        ObjectFit::None => 1.0,
        ObjectFit::ScaleDown => contain.min(1.0),
    };
    let (target_width, target_height) = (width * scale, height * scale);
    Rect::new(
        rect.center_x() - target_width / 2.0,
        rect.center_y() - target_height / 2.0,
        target_width,
        target_height,
    )
}

/// A CSS gradient's stops, each at its place: where the sheet left one
/// out, spread evenly between its neighbours, the first at 0 and the last
/// at 1.
fn gradient_of(gradient: &css::Gradient) -> Gradient {
    let last = gradient.stops.len().saturating_sub(1).max(1) as f32;
    let stops = gradient
        .stops
        .iter()
        .enumerate()
        .map(|(index, (stop_color, at))| {
            (at.unwrap_or(index as f32 / last), color::of(*stop_color))
        })
        .collect();
    Gradient { angle: gradient.angle, stops }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wide_picture_contained_is_centered_with_room_above_and_below() {
        let rect = Rect::new(0.0, 0.0, 100.0, 100.0);
        assert_eq!(
            fitted(rect, (200.0, 100.0), ObjectFit::Contain),
            Rect::new(0.0, 25.0, 100.0, 50.0)
        );
        assert_eq!(
            fitted(rect, (200.0, 100.0), ObjectFit::Cover),
            Rect::new(-50.0, 0.0, 200.0, 100.0)
        );
        assert_eq!(
            fitted(rect, (50.0, 50.0), ObjectFit::ScaleDown),
            Rect::new(25.0, 25.0, 50.0, 50.0)
        );
    }

    /// A page of `markup`, 200 by 100, white where it draws nothing.
    fn drawn(markup: &str, sheet: &str, scale: f32) -> Canvas {
        let mut page = bek_dom::Document::new();
        page.set_markup(bek_dom::ROOT, markup).unwrap().unwrap();
        page.add_stylesheet(sheet).unwrap();
        let (width, height) = (200.0 * scale, 100.0 * scale);
        let mut canvas = Canvas::new(width as u32, height as u32);
        canvas.clear(Color::WHITE);
        let at = crate::Viewport::new(Rect::new(0.0, 0.0, width, height), false);
        let at = crate::Viewport { scale, ..at };
        crate::draw(&mut page, at, &mut canvas, &mut Fonts::new(), &Images::default());
        canvas
    }

    /// The first and the last column of `rows` that is as `color`.
    fn columns(canvas: &Canvas, color: Color, rows: std::ops::Range<u32>) -> Option<(u32, u32)> {
        let width = canvas.width();
        let has = |x: &u32| rows.clone().any(|y| canvas.pixel(*x, y) == Some(color));
        Some(((0..width).find(has)?, (0..width).rev().find(has)?))
    }

    #[test]
    fn the_background_of_words_found_is_on_each_line_they_take_with_their_padding() {
        let markup = "<p>one <mark>two three four five six</mark> seven</p>";
        let sheet = "body, p { margin: 0 } p { width: 100px; font-size: 16px; line-height: 24px } \
                     mark { background: #ff0000; color: transparent; padding: 0 6px; \
                            border-radius: 4px }";
        let red = Color::rgb(0xFF_00_00);
        for scale in [1.0, 2.0] {
            let canvas = drawn(markup, sheet, scale);
            let line = |nth: f32| {
                let at = |y: f32| ((nth * 24.0 + y) * scale) as u32;
                let found = columns(&canvas, red, at(8.0)..at(16.0));
                found.map(|(from, to)| (from as f32 / scale, to as f32 / scale))
            };
            let (first, second) = (line(0.0).unwrap(), line(1.0).unwrap());
            assert!(first.0 > 25.0, "after the word before it: {first:?}");
            assert!(second.0 < 2.0, "from the start of the line it goes on in: {second:?}");
        }
    }

    #[test]
    fn code_is_in_letters_all_as_wide_and_what_is_slanted_leans_to_the_right() {
        let sheet = "body, p { margin: 0 } p { font-size: 20px; line-height: 30px }";
        let wide = |markup: &str| {
            let sheet = format!("{sheet} code {{ background: #ff0000; color: transparent }}");
            let canvas = drawn(markup, &sheet, 1.0);
            columns(&canvas, Color::rgb(0xFF_00_00), 0..30).map(|(from, to)| to - from)
        };
        assert_eq!(wide("<p><code>iiii</code></p>"), wide("<p><code>MMMM</code></p>"));
        let top = |markup: &str| {
            let canvas = drawn(markup, sheet, 1.0);
            let inked = |x: &u32| canvas.pixel(*x, 9).is_some_and(|color| color != Color::WHITE);
            (0..200).find(inked).unwrap()
        };
        assert!(top("<p><i>l</i></p>") > top("<p>l</p>"));
    }

    #[test]
    fn stops_left_out_are_spread_evenly() {
        let black = bek_dom::values::Color::BLACK;
        let gradient =
            css::Gradient { angle: 90.0, stops: vec![(black, None), (black, None), (black, None)] };
        let places: Vec<f32> = gradient_of(&gradient).stops.iter().map(|(at, _)| *at).collect();
        assert_eq!(places, [0.0, 0.5, 1.0]);
    }
}
