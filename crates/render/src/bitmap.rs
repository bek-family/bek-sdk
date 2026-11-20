//! Pictures in memory (decoded photos, an app's images), drawn scaled onto
//! the canvas.

use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};

use crate::{Canvas, Rect};

/// A picture, `width` by `height` pixels.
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
        let size = tiny_skia::IntSize::from_wh(width, height)?;
        Some(Self { pixmap: Pixmap::from_vec(rgba, size)? })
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
        if rect.is_empty() {
            return;
        }
        let scale_x = rect.width / bitmap.width() as f32;
        let scale_y = rect.height / bitmap.height() as f32;
        let transform = Transform::from_row(scale_x, 0.0, 0.0, scale_y, rect.x, rect.y);
        let paint = PixmapPaint {
            opacity: opacity.clamp(0.0, 1.0),
            quality: FilterQuality::Bilinear,
            ..PixmapPaint::default()
        };
        self.draw_pixmap(&bitmap.pixmap, paint, transform);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Color;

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
}
