//! A glyph's coverage laid over the canvas in a color.

use crate::{Canvas, Color};

/// An 8-bit coverage mask, `width` by `height`, a row after another.
pub(crate) struct Mask<'a> {
    pub data: &'a [u8],
    pub width: u32,
    pub height: u32,
}

/// Lays `mask` over `canvas` with its top-left corner at (`left`, `top`),
/// each pixel `color` as much as the mask covers it. What falls outside the
/// canvas's clip is left out.
pub(crate) fn blend_mask(canvas: &mut Canvas, mask: &Mask<'_>, left: i32, top: i32, color: Color) {
    let width = canvas.width() as i32;
    let clip = canvas.clip_rect();
    let clip_x = (clip.x.ceil() as i32)..(clip.right().floor() as i32);
    let clip_y = (clip.y.ceil() as i32)..(clip.bottom().floor() as i32);
    let columns = left.max(clip_x.start)..(left + mask.width as i32).min(clip_x.end);
    let rows = top.max(clip_y.start)..(top + mask.height as i32).min(clip_y.end);
    if columns.is_empty() || rows.is_empty() {
        return;
    }
    let pixels = canvas.rgba_mut();
    for y in rows {
        for x in columns.clone() {
            let coverage = mask.data[((y - top) as u32 * mask.width + (x - left) as u32) as usize];
            if coverage == 0 {
                continue;
            }
            let at = ((y * width + x) * 4) as usize;
            let pixel: &mut [u8; 4] = (&mut pixels[at..at + 4]).try_into().expect("four bytes");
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
    fn a_mask_partly_off_the_canvas_is_cut() {
        let mut canvas = Canvas::new(2, 2);
        canvas.clear(Color::BLACK);
        let data = [255; 9];
        let mask = Mask { data: &data, width: 3, height: 3 };
        blend_mask(&mut canvas, &mask, -1, -1, Color::WHITE);
        assert!(canvas.rgba().iter().all(|&byte| byte == 255));
    }
}
