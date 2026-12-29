//! How long the drawing of a moving frame takes on this machine, a phone's
//! whole screen: a card that opens, a whole screen copied, a page moved, and
//! a frame put in a screen's memory. Milliseconds, the median and the most.

use std::time::Instant;

use bek_render::{Bitmap, Canvas, Color, Memory, Order, Rect};

const SIZE: (u32, u32) = (1080, 2400);
const TIMES: usize = 60;

fn main() {
    let mut picture = Canvas::new(SIZE.0, SIZE.1);
    picture.shade_each(|x, y| Color::rgb(((x / 5) << 16) | ((y / 10) << 8) | (x ^ y) & 0xFF));
    let mut under = Canvas::new(SIZE.0, SIZE.1);
    under.shade_each(|x, y| Color::rgb(((y / 10) << 16) | (x / 5)));
    let mut canvas = Canvas::new(SIZE.0, SIZE.1);
    canvas.copy_from(&under);
    let whole = canvas.bounds();

    let mut was = Rect::default();
    measure("a card opening", |time| {
        let left = 1.0 - time as f32 / TIMES as f32;
        let card = whole.outset(-400.0 * left);
        let shape = (card, 60.0 * left);
        was = canvas.draw_card((&under, was), &picture, card, shape, 1.0);
    });
    measure("a screen copied", |_| canvas.copy_from(&under));
    measure("a page moved up", |_| canvas.shift(whole, (0, -37)));
    let moved = [1.0, 0.0, 0.0, 1.0, 37.0, 0.0];
    measure("a page moved and faded", |_| canvas.lay_through(&picture, moved, 0.6));
    measure("a page moved", |_| canvas.lay_through(&picture, moved, 1.0));
    let sticker =
        (0..320 * 320).flat_map(|at: u32| [200, 120, 40, if at % 7 < 5 { 255 } else { 90 }]);
    let sticker = Bitmap::from_rgba(320, 320, sticker.collect()).unwrap();
    let place = Rect::new(80.0, 900.5, 440.0, 440.0);
    measure("a sticker", |_| canvas.draw_bitmap(&sticker, place, 1.0));
    measure("a rounded photo", |_| {
        canvas.push_clip_rounded(place, 40.0);
        canvas.draw_bitmap(&sticker, place, 1.0);
        canvas.pop_clip();
    });
    let mut memory = vec![0u8; SIZE.0 as usize * SIZE.1 as usize * 4];
    let pitch = SIZE.0 as usize * 4;
    for order in [Order::Rgba, Order::Bgra] {
        measure(&format!("put in memory, {order:?}"), |_| {
            canvas.put(0..SIZE.1, &mut Memory { pixels: &mut memory, pitch, order });
        });
    }
}

fn measure(name: &str, mut frame: impl FnMut(usize)) {
    let mut took: Vec<f64> = (0..TIMES)
        .map(|time| {
            let began = Instant::now();
            frame(time);
            began.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    took.sort_by(f64::total_cmp);
    println!("{name:<24} {:>6.2} {:>6.2}", took[TIMES / 2], took[TIMES - 1]);
}
