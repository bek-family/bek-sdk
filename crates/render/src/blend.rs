//! A coverage — a glyph's, a shadow's — laid over the canvas in a color.

use crate::{Canvas, Color};

/// An 8-bit coverage mask, `width` by `height`, a row after another.
pub(crate) struct Mask<'a> {
    pub data: &'a [u8],
    pub width: u32,
    pub height: u32,
}

/// Where a mask is stretched along one of its sides: the pixel at `at`
/// stands for itself and for `more` after it. By default, nowhere.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Stretch {
    pub at: u32,
    pub more: u32,
}

impl Stretch {
    /// The mask's pixel that stands for this one of what it covers.
    pub(crate) fn source(self, pixel: u32) -> u32 {
        if pixel <= self.at { pixel } else { pixel.saturating_sub(self.more).max(self.at) }
    }
}

/// Lays `mask` over `canvas` with its top-left corner at (`left`, `top`),
/// each pixel `color` as much as the mask covers it. What falls outside the
/// canvas's clip is left out.
pub(crate) fn blend_mask(canvas: &mut Canvas, mask: &Mask<'_>, left: i32, top: i32, color: Color) {
    blend_stretched(canvas, mask, (Stretch::default(), Stretch::default()), (left, top), color);
}

/// Lays `mask` over `canvas` as `blend_mask` does, stretched across and
/// down.
pub(crate) fn blend_stretched(
    canvas: &mut Canvas,
    mask: &Mask<'_>,
    (across, down): (Stretch, Stretch),
    (left, top): (i32, i32),
    color: Color,
) {
    let stride = canvas.width() as usize * 4;
    let (clip_x, clip_y) = canvas.pixels_in(canvas.clip_rect());
    let (width, height) = ((mask.width + across.more) as i32, (mask.height + down.more) as i32);
    let columns = left.max(clip_x.start as i32)..(left + width).min(clip_x.end as i32);
    let rows = top.max(clip_y.start as i32)..(top + height).min(clip_y.end as i32);
    if columns.is_empty() || rows.is_empty() {
        return;
    }
    // The columns before the stretched one, those it stands for, and those
    // after: each as the mask has it.
    let (first, last) = ((columns.start - left) as u32, (columns.end - left) as u32);
    let (from, to) = (across.at.clamp(first, last), (across.at + across.more).clamp(first, last));
    let pixels = canvas.rgba_mut();
    for y in rows {
        let source = down.source((y - top) as u32) * mask.width;
        let covered = &mask.data[source as usize..][..mask.width as usize];
        let line = &mut pixels[y as usize * stride..][..stride];
        let line = &mut line[columns.start as usize * 4..columns.end as usize * 4];
        let (line, _) = line.as_chunks_mut::<4>();
        let (before, rest) = line.split_at_mut((from - first) as usize);
        let (alike, after) = rest.split_at_mut((to - from) as usize);
        lay(before, &covered[first.min(across.at) as usize..], color);
        if let Some(&coverage) = covered.get(across.at as usize).filter(|&&coverage| coverage > 0) {
            for pixel in alike {
                over(pixel, color, coverage);
            }
        }
        lay(after, &covered[to.saturating_sub(across.more) as usize..], color);
    }
}

/// `color` over each pixel, as much as its coverage.
fn lay(pixels: &mut [[u8; 4]], covered: &[u8], color: Color) {
    for (pixel, &coverage) in pixels.iter_mut().zip(covered) {
        if coverage > 0 {
            over(pixel, color, coverage);
        }
    }
}

/// `color`, `coverage` of it, over a premultiplied pixel.
fn over(pixel: &mut [u8; 4], color: Color, coverage: u8) {
    let alpha = u32::from(color.alpha) * u32::from(coverage) / 255;
    let keep = 255 - alpha;
    let source = [color.red, color.green, color.blue];
    for (channel, value) in pixel.iter_mut().zip(source) {
        *channel = ((u32::from(value) * alpha + u32::from(*channel) * keep) / 255) as u8;
    }
    pixel[3] = (alpha + u32::from(pixel[3]) * keep / 255) as u8;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_coverage_paints_the_color() {
        let mut pixel = [0, 0, 0, 255];
        over(&mut pixel, Color::WHITE, 255);
        assert_eq!(pixel, [255, 255, 255, 255]);
    }

    #[test]
    fn half_coverage_mixes_halfway() {
        let mut pixel = [0, 0, 0, 255];
        over(&mut pixel, Color::WHITE, 128);
        assert_eq!(pixel, [128, 128, 128, 255]);
    }

    #[test]
    fn a_stretched_mask_repeats_its_middle_wherever_it_is_cut() {
        let data = [10, 20, 30, 40, 50, 60, 70, 80, 90];
        let mask = Mask { data: &data, width: 3, height: 3 };
        let stretch = Stretch { at: 1, more: 4 };
        let whole: Vec<u8> = (0..7)
            .flat_map(|y| (0..7).map(move |x| (stretch.source(y) * 3 + stretch.source(x)) as usize))
            .map(|at| data[at])
            .collect();
        let whole = Mask { data: &whole, width: 7, height: 7 };
        for (left, top) in (-7..5).flat_map(|left| (-7..5).map(move |top| (left, top))) {
            let [mut stretched, mut plain] = [Canvas::new(5, 5), Canvas::new(5, 5)];
            blend_stretched(&mut stretched, &mask, (stretch, stretch), (left, top), Color::WHITE);
            blend_mask(&mut plain, &whole, left, top, Color::WHITE);
            assert_eq!(stretched.rgba(), plain.rgba(), "at {left}, {top}");
        }
    }

    #[test]
    fn a_mask_partly_off_the_canvas_is_cut() {
        let mut canvas = Canvas::new(2, 2);
        canvas.clear(Color::BLACK);
        let data = [255; 9];
        let mask = Mask { data: &data, width: 3, height: 3 };
        blend_mask(&mut canvas, &mask, -1, -1, Color::WHITE);
        assert!(canvas.rgba().iter().all(|&byte| byte == 255));
    }
}
