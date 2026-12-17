//! How long a frame of a page being scrolled takes on this machine, on a
//! phone's whole screen: the page drawn again where it must be, taken to the
//! screen's canvas, and put in a screen's memory. Milliseconds, the median
//! and the most.

use std::fmt::Write as _;
use std::time::Instant;

use bek_dom as dom;
use bek_page::{Drawn, Images, Viewport};
use render::{Canvas, Color, Fonts, Memory, Order, Rect, Roll};

const SIZE: (u32, u32) = (1080, 2400);
const SCALE: f32 = 3.0;
const FRAMES: usize = 120;

fn main() {
    let mut document = page();
    let (mut anew, mut canvas) = (Canvas::new(SIZE.0, SIZE.1), Canvas::new(SIZE.0, SIZE.1));
    let rect = Rect::new(0.0, 100.0, SIZE.0 as f32, SIZE.1 as f32 - 240.0);
    let viewport = Viewport { rect, dark: false, scale: SCALE };
    let (mut fonts, images, mut drawn) = (Fonts::new(), Images::default(), Drawn::kept_elsewhere());
    let mut roll = Roll::new(canvas.cells(rect));
    let mut memory = vec![0u8; SIZE.0 as usize * SIZE.1 as usize * 4];
    let pitch = SIZE.0 as usize * 4;
    let mut took: [Vec<f64>; 4] = Default::default();
    for frame in 0..FRAMES {
        let dy = if frame < FRAMES / 2 { 14.0 } else { -14.0 };
        bek_page::scroll_at(&mut document, viewport, (540.0, 1200.0), (0.0, dy * SCALE));
        let mut at = [Instant::now(); 4];
        let parts = (&mut anew, &mut fonts, &images);
        let change = drawn.draw(&mut document, viewport, parts, None, Color::rgb(0xF2_F3_F7));
        if let Some((area, by)) = change.moved {
            roll.shift(area, by);
        }
        change.places.iter().for_each(|place| roll.take(&anew, *place));
        at[1] = Instant::now();
        canvas.unroll(&roll);
        at[2] = Instant::now();
        canvas.put(0..SIZE.1, &mut Memory { pixels: &mut memory, pitch, order: Order::Rgba });
        at[3] = Instant::now();
        for (took, (from, to)) in took.iter_mut().zip([(0, 1), (1, 2), (2, 3), (0, 3)]) {
            took.push((at[to] - at[from]).as_secs_f64() * 1000.0);
        }
    }
    for (name, mut took) in ["the page", "taken", "put in memory", "all"].into_iter().zip(took) {
        took.sort_by(f64::total_cmp);
        println!("{name:<14} {:>6.2} {:>6.2}", took[FRAMES / 2], took[FRAMES - 2]);
    }
}

/// A page of settings, longer than the screen.
fn page() -> dom::Document {
    let rows = (0..60).fold(String::new(), |mut rows, at| {
        let _ = write!(
            rows,
            "<div class='row'><i></i><div class='words'><b>Setting number {at}</b>\
             <span>What it does, in a few words</span></div></div>"
        );
        rows
    });
    let mut document = dom::Document::new();
    document.set_markup(dom::ROOT, &format!("<div class='list'>{rows}</div>")).unwrap().unwrap();
    let sheet = "body { margin: 0; padding: 12px; background: #f2f3f7; font-size: 16px; } \
        .list { border-radius: 20px; background: #ffffff; } \
        .row { display: flex; align-items: center; gap: 12px; padding: 14px 16px; } \
        .row i { width: 36px; height: 36px; border-radius: 12px; background: #2f80ed; } \
        .words { display: flex; flex-direction: column; } \
        .words span { font-size: 13px; color: #6b7280; }";
    document.add_stylesheet(sheet).unwrap();
    document
}
