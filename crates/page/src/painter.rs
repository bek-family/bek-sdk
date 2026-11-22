//! A page's display list drawn on the canvas: bek-host decides what to draw
//! where; this turns each item into `render`'s shapes, text and pictures.

use bek_dom::layout;
use bek_dom::paint::Item;
use bek_dom::style::{self as css, BorderStyle, ObjectFit};
use bek_dom::values as css_color;
use render::{Canvas, Color, Corners, Fonts, Gradient, Rect, Shadow};

use crate::images::Images;
use crate::{color, controls, text};

/// What a page is drawn with, and where on the canvas its top-left is.
pub struct Painter<'a> {
    pub canvas: &'a mut Canvas,
    pub fonts: &'a mut Fonts,
    pub images: &'a Images,
    pub origin: (f32, f32),
}

impl Painter<'_> {
    /// One item of the display list.
    pub fn item(&mut self, item: &Item) {
        match item {
            Item::Clip(rect) => self.canvas.push_clip(self.place(rect)),
            Item::Unclip => self.canvas.pop_clip(),
            Item::Shadow { rect, radius, shadow } => self.shadow(rect, *radius, shadow),
            Item::Fill { rect, radius, color } => {
                self.canvas.fill(self.place(rect), Corners(*radius), color::of(*color));
            }
            Item::Gradient { rect, radius, gradient } => {
                let gradient = gradient_of(gradient);
                self.canvas.fill_gradient(self.place(rect), Corners(*radius), &gradient);
            }
            Item::Border { rect, radius, widths, colors, style } => {
                self.border(self.place(rect), *radius, (*widths, *colors), *style);
            }
            Item::Text { rect, paragraph } => self.text(rect, paragraph),
            Item::Image { rect, handle, opacity, fit, radius } => {
                self.image(rect, *handle, (*opacity, *fit), *radius);
            }
            control => controls::draw(self, control),
        }
    }

    /// A page box at its place on the canvas.
    pub fn place(&self, rect: &layout::Rect) -> Rect {
        Rect::new(rect.x + self.origin.0, rect.y + self.origin.1, rect.w, rect.h)
    }

    fn shadow(&mut self, rect: &layout::Rect, radius: [f32; 4], shadow: &css::Shadow) {
        // A shadow inside its box (`inset`) is not drawn.
        if shadow.inset {
            return;
        }
        let shadow = Shadow {
            offset: (shadow.x, shadow.y),
            blur: shadow.blur,
            spread: shadow.spread,
            color: shadow.color.map_or(Color::BLACK, color::of),
        };
        self.canvas.shadow(self.place(rect), Corners(radius), shadow);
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
            self.canvas.stroke_inside(rect, Corners(radius), top, color::of(colors[0]));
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
        let width = Some(rect.w + 1.0);
        let laid_out = self.fonts.paragraph(&rich.spans(), text::flow_of(paragraph), width);
        let place = self.place(rect);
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
            self.canvas.push_clip_rounded(place, Corners(radius));
        }
        self.canvas.draw_bitmap(bitmap, target, opacity);
        self.canvas.pop_clip();
    }
}

/// Where a picture of `natural` size goes in `rect`, as `fit` says.
fn fitted(rect: Rect, (width, height): (f32, f32), fit: ObjectFit) -> Rect {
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

    #[test]
    fn stops_left_out_are_spread_evenly() {
        let black = bek_dom::values::Color::BLACK;
        let gradient =
            css::Gradient { angle: 90.0, stops: vec![(black, None), (black, None), (black, None)] };
        let places: Vec<f32> = gradient_of(&gradient).stops.iter().map(|(at, _)| *at).collect();
        assert_eq!(places, [0.0, 0.5, 1.0]);
    }
}
