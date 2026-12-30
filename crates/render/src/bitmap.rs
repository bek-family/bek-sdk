//! Pictures in memory (decoded photos, an app's images), drawn scaled onto
//! the canvas.

use tiny_skia::{
    FillRule, FilterQuality, Paint, PathBuilder, Pattern, Pixmap, SpreadMode, Transform,
};

use crate::shapes::push_rounded_rect;
use crate::stretched::{Lay, Pixels};
use crate::{Canvas, Corners, Rect};

/// A picture, `width` by `height` pixels.
#[derive(Clone)]
pub struct Bitmap {
    pixmap: Pixmap,
    /// Whether it is only let through to what shows it.
    through: bool,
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
        Some(Self { pixmap: Pixmap::from_vec(rgba, size)?, through: false })
    }

    /// A picture so large that is shown by another, as a screen shows one
    /// under its frame by itself: where it is, the canvas is left clear, and
    /// what is drawn over it is laid over that. Its pixels are not here.
    #[must_use]
    pub fn through(width: u32, height: u32) -> Option<Self> {
        // The memory is asked for and never touched: it takes none.
        Some(Self { pixmap: Pixmap::new(width, height)?, through: true })
    }

    /// Whether it is such a one.
    #[must_use]
    pub fn is_through(&self) -> bool {
        self.through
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
            let how = if bitmap.through { Lay::Clear } else { Lay::over(opacity) };
            self.stretch(&Pixels::of(bitmap.pixmap.data(), bitmap.width()), rect, how);
        }
    }

    /// The picture stretched over `rect` under what is drawn there, within the
    /// clip: seen where the canvas is clear, as one let through left it
    /// ([`Bitmap::through`]).
    pub fn draw_bitmap_under(&mut self, bitmap: &Bitmap, rect: Rect) {
        if !rect.is_empty() {
            let picture = Pixels::of(bitmap.pixmap.data(), bitmap.width());
            self.stretch(&picture, rect, Lay::Under);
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
    fn what_is_drawn_over_a_picture_let_through_is_so_over_it_put_under_later() {
        let pixel = |at: u32| [(at * 9 % 256) as u8, (at * 5 % 256) as u8, 40, 255];
        let picture = Bitmap::from_rgba(12, 12, (0..144).flat_map(pixel).collect()).unwrap();
        let through = Bitmap::through(12, 12).unwrap();
        assert!(through.is_through() && !picture.is_through());
        let place = Rect::new(6.0, 4.0, 48.0, 48.0);
        let drawn = |picture: &Bitmap| {
            let mut canvas = Canvas::new(60, 60);
            canvas.clear(Color::rgb(0x20_40_60));
            canvas.push_clip_rounded(place, 11.0);
            canvas.draw_bitmap(picture, place, 1.0);
            canvas.pop_clip();
            canvas.fill(Rect::new(20.0, 20.0, 30.0, 30.0), 6.0, Color::BLACK.with_alpha(102));
            canvas.fill(Rect::new(0.0, 30.0, 40.0, 6.0), 0.0, Color::WHITE);
            canvas
        };
        let (whole, mut later) = (drawn(&picture), drawn(&through));
        assert_eq!(later.rgba()[(12 * 60 + 12) * 4..][..4], [0; 4], "clear where it is seen");
        later.draw_bitmap_under(&picture, place);
        let off = whole.rgba().iter().zip(later.rgba()).map(|(a, b)| a.abs_diff(*b)).max();
        assert!(off <= Some(2), "{off:?}");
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
