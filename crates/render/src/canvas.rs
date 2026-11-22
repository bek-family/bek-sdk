//! What a frame is drawn on: the screen's pixels in memory, RGBA with alpha
//! premultiplied, and the clip that limits what is drawn on them.

use tiny_skia::{FillRule, Mask, Paint, Path, PathBuilder, Pixmap, PixmapPaint, Transform};

use crate::shapes::Corners;
use crate::{Color, Rect};

/// A picture in memory, `width` by `height` pixels.
pub struct Canvas {
    pixmap: Pixmap,
    /// The clips in force, innermost last; each already within the one
    /// before it.
    clips: Vec<Clip>,
    /// The shadows drawn last, blurred.
    pub(crate) shadows: Vec<crate::shadow::Blurred>,
}

/// What may be drawn on: a box, and the same box as a mask for the shapes
/// tiny-skia fills.
struct Clip {
    rect: Rect,
    mask: Mask,
}

impl Canvas {
    /// A transparent canvas.
    ///
    /// # Panics
    ///
    /// When either side is 0.
    #[must_use]
    pub fn new(width: u32, height: u32) -> Self {
        let pixmap = Pixmap::new(width, height).expect("a canvas is at least a pixel");
        Self { pixmap, clips: Vec::new(), shadows: Vec::new() }
    }

    #[must_use]
    pub fn width(&self) -> u32 {
        self.pixmap.width()
    }

    #[must_use]
    pub fn height(&self) -> u32 {
        self.pixmap.height()
    }

    /// The whole canvas as a box.
    #[must_use]
    pub fn bounds(&self) -> Rect {
        Rect::new(0.0, 0.0, self.width() as f32, self.height() as f32)
    }

    /// The pixels, premultiplied RGBA, a row after another.
    #[must_use]
    pub fn rgba(&self) -> &[u8] {
        self.pixmap.data()
    }

    pub(crate) fn rgba_mut(&mut self) -> &mut [u8] {
        self.pixmap.data_mut()
    }

    /// Every pixel the color, whatever the clip.
    pub fn clear(&mut self, color: Color) {
        self.pixmap.fill(color.to_skia());
    }

    /// Another canvas of the same size copied over this one, whatever the
    /// clip.
    ///
    /// # Panics
    ///
    /// When the sizes differ.
    pub fn copy_from(&mut self, other: &Self) {
        assert_eq!(
            (self.width(), self.height()),
            (other.width(), other.height()),
            "a canvas is copied from one of its size",
        );
        self.pixmap.data_mut().copy_from_slice(other.pixmap.data());
    }

    /// Every pixel set to the color `shade` gives for its place, for a
    /// picture worked out pixel by pixel, as the wallpaper is.
    pub fn shade_each(&mut self, shade: impl Fn(u32, u32) -> Color) {
        let width = self.width();
        let pixels = self.pixmap.data_mut().as_chunks_mut::<4>().0;
        for (index, pixel) in pixels.iter_mut().enumerate() {
            let index = index as u32;
            let color = shade(index % width, index / width);
            let alpha = u16::from(color.alpha);
            let premultiplied = |channel: u8| ((u16::from(channel) * alpha + 127) / 255) as u8;
            *pixel = [
                premultiplied(color.red),
                premultiplied(color.green),
                premultiplied(color.blue),
                color.alpha,
            ];
        }
    }

    /// The color of the pixel at (`x`, `y`), alpha premultiplied; `None`
    /// outside the canvas.
    #[must_use]
    pub fn pixel(&self, x: u32, y: u32) -> Option<Color> {
        if x >= self.width() || y >= self.height() {
            return None;
        }
        let pixel = self.pixmap.pixel(x, y)?;
        Some(Color {
            red: pixel.red(),
            green: pixel.green(),
            blue: pixel.blue(),
            alpha: pixel.alpha(),
        })
    }

    /// Limits what is drawn next to `rect`, within the clip already in
    /// force, until the matching [`Canvas::pop_clip`].
    ///
    /// # Panics
    ///
    /// Never: a mask of the canvas's own size can always be made.
    pub fn push_clip(&mut self, rect: Rect) {
        let rect = rect.intersection(&self.clip_rect());
        let mut mask = Mask::new(self.width(), self.height()).expect("the canvas's size");
        if let Some(path) = rect_path(rect) {
            mask.fill_path(&path, FillRule::Winding, false, Transform::identity());
        }
        self.clips.push(Clip { rect, mask });
    }

    /// Drawing limited to `rect` with its corners rounded, within the clip
    /// in force, its rounded edge smoothed: a picture in a rounded box.
    /// Until the matching [`Canvas::pop_clip`].
    ///
    /// # Panics
    ///
    /// Never: a mask of the canvas's own size can always be made.
    pub fn push_clip_rounded(&mut self, rect: Rect, corners: impl Into<Corners>) {
        let bounds = rect.intersection(&self.clip_rect());
        let mut mask = if let Some(clip) = self.clips.last() {
            clip.mask.clone()
        } else {
            let mut whole = Mask::new(self.width(), self.height()).expect("the canvas's size");
            whole.data_mut().fill(255);
            whole
        };
        let mut builder = PathBuilder::new();
        crate::shapes::push_rounded_rect(&mut builder, rect, corners.into());
        if let Some(path) = builder.finish() {
            mask.intersect_path(&path, FillRule::Winding, true, Transform::identity());
        }
        self.clips.push(Clip { rect: bounds, mask });
    }

    /// Ends the innermost clip.
    pub fn pop_clip(&mut self) {
        self.clips.pop();
    }

    /// Where drawing is allowed now: the innermost clip, else the canvas.
    #[must_use]
    pub fn clip_rect(&self) -> Rect {
        self.clips.last().map_or_else(|| self.bounds(), |clip| clip.rect)
    }

    /// The part of the canvas inside `rect`, to whole pixels, as a canvas of
    /// its own; `None` when `rect` is not within it.
    #[must_use]
    pub fn cropped(&self, rect: Rect) -> Option<Canvas> {
        let (x, y) = (rect.x.round() as i32, rect.y.round() as i32);
        let (width, height) = (rect.width.round() as u32, rect.height.round() as u32);
        let area = tiny_skia::IntRect::from_xywh(x, y, width, height)?;
        // tiny-skia cuts out what of `rect` is on the canvas; a part sticking
        // out is refused instead, so that a part is always the size asked.
        let inside = area.right() <= self.pixmap.width() as i32
            && area.bottom() <= self.pixmap.height() as i32
            && x >= 0
            && y >= 0;
        inside.then(|| self.pixmap.clone_rect(area)).flatten().map(|pixmap| Self {
            pixmap,
            clips: Vec::new(),
            shadows: Vec::new(),
        })
    }

    /// Its pixels, for another canvas to draw.
    pub(crate) fn pixmap(&self) -> &Pixmap {
        &self.pixmap
    }

    /// A path filled with a paint, within the clip.
    pub(crate) fn fill_path(&mut self, path: &Path, paint: &Paint<'_>, rule: FillRule) {
        let mask = self.clips.last().map(|clip| &clip.mask);
        self.pixmap.fill_path(path, paint, rule, Transform::identity(), mask);
    }

    /// A picture drawn through `transform`, within the clip.
    pub(crate) fn draw_pixmap(
        &mut self,
        pixmap: &Pixmap,
        paint: PixmapPaint,
        transform: Transform,
    ) {
        let mask = self.clips.last().map(|clip| &clip.mask);
        self.pixmap.draw_pixmap(0, 0, pixmap.as_ref(), &paint, transform, mask);
    }
}

fn rect_path(rect: Rect) -> Option<Path> {
    let rect = tiny_skia::Rect::from_xywh(rect.x, rect.y, rect.width, rect.height)?;
    Some(PathBuilder::from_rect(rect))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rounded_clip_leaves_its_corners_out() {
        let mut canvas = Canvas::new(40, 40);
        canvas.clear(Color::WHITE);
        canvas.push_clip_rounded(Rect::new(0.0, 0.0, 40.0, 40.0), 12.0);
        canvas.fill(Rect::new(0.0, 0.0, 40.0, 40.0), 0.0, Color::BLACK);
        canvas.pop_clip();
        assert_eq!(canvas.pixel(0, 0), Some(Color::WHITE), "the corner is outside");
        assert_eq!(canvas.pixel(20, 20), Some(Color::BLACK));
        assert_eq!(canvas.pixel(0, 20), Some(Color::BLACK), "an edge's middle is inside");
    }

    #[test]
    fn each_pixel_is_shaded_by_its_place() {
        let mut canvas = Canvas::new(3, 2);
        canvas.shade_each(|x, y| if x == 2 && y == 1 { Color::WHITE } else { Color::BLACK });
        assert_eq!(canvas.pixel(2, 1), Some(Color::WHITE));
        assert_eq!(canvas.pixel(0, 0), Some(Color::BLACK));
        assert_eq!(canvas.pixel(3, 0), None);
    }

    #[test]
    fn a_clip_keeps_drawing_inside_it_and_ends_when_popped() {
        let mut canvas = Canvas::new(20, 20);
        canvas.clear(Color::BLACK);
        canvas.push_clip(Rect::new(0.0, 0.0, 10.0, 20.0));
        canvas.fill(canvas.bounds(), 0.0, Color::WHITE);
        assert_eq!(canvas.pixel(5, 5), Some(Color::WHITE));
        assert_eq!(canvas.pixel(15, 5), Some(Color::BLACK));
        canvas.pop_clip();
        canvas.fill(canvas.bounds(), 0.0, Color::WHITE);
        assert_eq!(canvas.pixel(15, 5), Some(Color::WHITE));
    }

    #[test]
    fn a_clip_inside_a_clip_is_their_meeting() {
        let mut canvas = Canvas::new(20, 20);
        canvas.push_clip(Rect::new(0.0, 0.0, 10.0, 10.0));
        canvas.push_clip(Rect::new(5.0, 5.0, 10.0, 10.0));
        assert_eq!(canvas.clip_rect(), Rect::new(5.0, 5.0, 5.0, 5.0));
    }
}
