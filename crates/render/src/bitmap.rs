//! Pictures in memory (decoded photos, an app's images), drawn scaled onto
//! the canvas.

use tiny_skia::{
    FillRule, FilterQuality, Paint, PathBuilder, Pattern, Pixmap, SpreadMode, Transform,
};

use crate::shapes::push_rounded_rect;
use crate::stretched::Pixels;
use crate::{Canvas, Corners, Rect};

/// A picture, `width` by `height` pixels.
#[derive(Clone)]
pub struct Bitmap {
    pixmap: Pixmap,
}

impl Bitmap {
    /// A picture from straight (not premultiplied) RGBA pixels, a row after
    /// another; `None` when the size is 0 or does not match the pixels.
    #[must_use]
    pub fn from_rgba(width: u32, height: u32, mut rgba: Vec<u8>) -> Option<Self> {
        if rgba.len() != width as usize * height as usize * 4 {
            return None;
        }
        for pixel in rgba.as_chunks_mut::<4>().0 {
            let alpha = u16::from(pixel[3]);
            for channel in &mut pixel[..3] {
                *channel = ((u16::from(*channel) * alpha + 127) / 255) as u8;
            }
        }
        Self::from_premultiplied(width, height, rgba)
    }

    /// The same from pixels premultiplied already.
    #[must_use]
    pub fn from_premultiplied(width: u32, height: u32, rgba: Vec<u8>) -> Option<Self> {
        let size = tiny_skia::IntSize::from_wh(width, height)?;
        Some(Self { pixmap: Pixmap::from_vec(rgba, size)? })
    }

    #[cfg(test)]
    pub(crate) fn pixmap(&self) -> &Pixmap {
        &self.pixmap
    }

    #[must_use]
    pub fn width(&self) -> u32 {
        self.pixmap.width()
    }

    #[must_use]
    pub fn height(&self) -> u32 {
        self.pixmap.height()
    }
}

impl Canvas {
    /// The picture stretched over `rect`, `opacity` opaque, within the clip.
    pub fn draw_bitmap(&mut self, bitmap: &Bitmap, rect: Rect, opacity: f32) {
        if !rect.is_empty() {
            let (all, width) = (bitmap.pixmap.data().as_chunks().0, bitmap.width() as usize);
            self.stretch(&Pixels { all, width }, rect, opacity);
        }
    }

    /// Another canvas stretched over `rect`, its corners rounded, within
    /// the clip: an app's last screen as a card.
    pub fn draw_canvas(&mut self, source: &Canvas, rect: Rect, corners: impl Into<Corners>) {
        self.draw_canvas_faded(source, rect, corners, 1.0);
    }

    /// The same, `opacity` of it (0 to 1) over what is under it: a card
    /// that comes out of, or goes into, what is behind it.
    pub fn draw_canvas_faded(
        &mut self,
        source: &Canvas,
        rect: Rect,
        corners: impl Into<Corners>,
        opacity: f32,
    ) {
        if rect.is_empty() || opacity <= 0.0 {
            return;
        }
        let scale_x = rect.width / source.width() as f32;
        let scale_y = rect.height / source.height() as f32;
        let transform = Transform::from_row(scale_x, 0.0, 0.0, scale_y, rect.x, rect.y);
        let shader = Pattern::new(
            source.pixmap().as_ref(),
            SpreadMode::Pad,
            FilterQuality::Bilinear,
            opacity.min(1.0),
            transform,
        );
        let paint = Paint { shader, anti_alias: true, ..Paint::default() };
        let mut builder = PathBuilder::new();
        push_rounded_rect(&mut builder, rect, corners.into());
        if let Some(path) = builder.finish() {
            self.fill_path(&path, &paint, FillRule::Winding);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Color;

    #[test]
    fn a_canvas_drawn_half_faded_is_half_over_what_is_under() {
        let mut white = Canvas::new(4, 4);
        white.clear(Color::WHITE);
        let mut canvas = Canvas::new(4, 4);
        canvas.clear(Color::BLACK);
        canvas.draw_canvas_faded(&white, canvas.bounds(), 0.0, 0.5);
        let pixel = canvas.pixel(2, 2).unwrap();
        assert!((126..=129).contains(&pixel.red), "{pixel:?}");
        canvas.draw_canvas_faded(&white, canvas.bounds(), 0.0, 0.0);
        assert_eq!(canvas.pixel(2, 2), Some(pixel), "nothing of it at 0");
    }

    #[test]
    fn a_picture_is_premultiplied_and_must_fit_its_size() {
        assert!(Bitmap::from_rgba(2, 2, vec![0; 12]).is_none());
        assert!(Bitmap::from_rgba(1, 1, vec![255, 0, 0, 128]).is_some());
    }

    #[test]
    fn a_picture_stretched_covers_its_box() {
        let red = Bitmap::from_rgba(1, 1, vec![255, 0, 0, 255]).unwrap();
        let mut canvas = Canvas::new(20, 20);
        canvas.clear(Color::BLACK);
        canvas.draw_bitmap(&red, Rect::new(5.0, 5.0, 10.0, 10.0), 1.0);
        assert_eq!(canvas.pixel(10, 10), Some(Color::rgb(0xFF_00_00)));
        assert_eq!(canvas.pixel(2, 2), Some(Color::BLACK));
    }

    #[test]
    fn a_canvas_drawn_smaller_covers_its_box_but_its_rounded_corners() {
        let mut source = Canvas::new(40, 80);
        source.clear(Color::rgb(0x00_00_FF));
        let mut canvas = Canvas::new(40, 60);
        canvas.clear(Color::BLACK);
        canvas.draw_canvas(&source, Rect::new(10.0, 10.0, 20.0, 40.0), 6.0);
        assert_eq!(canvas.pixel(20, 30), Some(Color::rgb(0x00_00_FF)));
        assert_eq!(canvas.pixel(10, 10), Some(Color::BLACK), "a rounded corner");
        assert_eq!(canvas.pixel(5, 30), Some(Color::BLACK));
    }

    #[test]
    fn a_part_of_a_canvas_is_cut_out_whole() {
        let mut canvas = Canvas::new(30, 30);
        canvas.clear(Color::BLACK);
        canvas.fill(Rect::new(10.0, 10.0, 10.0, 10.0), 0.0, Color::WHITE);
        let part = canvas.cropped(Rect::new(10.0, 10.0, 10.0, 20.0)).unwrap();
        assert_eq!((part.width(), part.height()), (10, 20));
        assert_eq!(part.pixel(5, 5), Some(Color::WHITE));
        assert_eq!(part.pixel(5, 15), Some(Color::BLACK));
        assert!(canvas.cropped(Rect::new(25.0, 25.0, 10.0, 10.0)).is_none());
    }
}
