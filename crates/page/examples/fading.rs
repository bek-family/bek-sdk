//! How long a frame of a page that fades in as it moves takes on this
//! machine, on a phone's whole screen, as an app's tab does when another is
//! tapped: the page drawn, taken to what keeps it, and put in a screen's
//! memory. Milliseconds: the first frame, the median and the most of the
//! others.

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use bek_dom as dom;
use bek_page::{Drawn, Images, Moves, Viewport};
use render::{Canvas, Color, Fonts, Memory, Order, Rect, Roll};

const SIZE: (u32, u32) = (1080, 2400);
const SCALE: f32 = 2.75;
/// How far on each frame is, and how many a tab takes; and how many tabs.
const FRAME: Duration = Duration::from_micros(8_333);
const FRAMES: u32 = 38;
const TURNS: u32 = 8;

fn main() {
    let mut document = page();
    let tabs = ["one", "two"].map(|id| document.element_by_id(id).unwrap());
    let mut anew = Canvas::new(SIZE.0, SIZE.1);
    let rect = Rect::new(0.0, 100.0, SIZE.0 as f32, SIZE.1 as f32 - 240.0);
    let viewport = Viewport { scale: SCALE, ..Viewport::new(rect, false) };
    let (mut fonts, images, mut drawn) = (Fonts::new(), Images::default(), Drawn::kept_elsewhere());
    let mut roll = Roll::of(&anew, anew.cells(rect));
    let mut memory = vec![0u8; SIZE.0 as usize * SIZE.1 as usize * 4];
    let pitch = SIZE.0 as usize * 4;
    let start = Instant::now();
    let mut moves = Moves::new(start);
    let mut took: [Vec<f64>; 4] = Default::default();
    let mut first = [0.0; 4];
    for frame in 0..FRAMES * TURNS {
        if frame % FRAMES == 0 {
            turn(&mut document, tabs, (frame / FRAMES % 2) as usize);
        }
        let mut at = [Instant::now(); 4];
        moves.tell(&mut document, start + FRAME * frame, Some(1.0));
        let parts = (&mut anew, &mut fonts, &images);
        let change = drawn.draw(&mut document, viewport, parts, None, Color::WHITE);
        let _ = moves.next(&document);
        at[1] = Instant::now();
        change.keep(&mut roll, &mut anew);
        at[2] = Instant::now();
        roll.put(0..SIZE.1, &mut Memory { pixels: &mut memory, pitch, order: Order::Rgba });
        at[3] = Instant::now();
        for (index, (from, to)) in [(0, 1), (1, 2), (2, 3), (0, 3)].into_iter().enumerate() {
            let ms = (at[to] - at[from]).as_secs_f64() * 1000.0;
            match frame % FRAMES {
                0 => first[index] = f64::max(first[index], ms),
                1..27 => took[index].push(ms),
                _ => {}
            }
        }
    }
    print(took, first);
}

fn print(took: [Vec<f64>; 4], first: [f64; 4]) {
    println!("{:<14} {:>6} {:>6} {:>6}", "", "first", "median", "most");
    let names = ["the page", "kept", "put in memory", "all"];
    for ((name, mut took), first) in names.into_iter().zip(took).zip(first) {
        took.sort_by(f64::total_cmp);
        println!(
            "{name:<14} {first:>6.2} {:>6.2} {:>6.2}",
            took[took.len() / 2],
            took[took.len() - 1]
        );
    }
}

/// Another of the tabs tapped.
fn turn(document: &mut dom::Document, tabs: [dom::NodeId; 2], on: usize) {
    document.set_attribute(tabs[on], "class", "tab from").unwrap();
    document.set_attribute(tabs[1 - on], "class", "tab gone").unwrap();
}

/// Two lists of people, one of them on the page, under a bar.
fn page() -> dom::Document {
    let list = |id: &str| {
        let rows = (0..14).fold(String::new(), |mut rows, at| {
            let _ = write!(
                rows,
                "<div class='row'><i></i><div class='words'><b>Somebody {at} of {id}</b>\
                 <span>What they wrote last, in a few words</span></div></div>"
            );
            rows
        });
        format!("<div class='tab' id='{id}'><div class='list'>{rows}</div></div>")
    };
    let mut document = dom::Document::new();
    let markup = format!("{}{}<div class='bar'>Chats</div>", list("one"), list("two"));
    document.set_markup(dom::ROOT, &markup).unwrap().unwrap();
    let sheet = "body { margin: 0; background: #1d2733; color: #ffffff; font-size: 16px; } \
        .tab { position: absolute; top: 0; left: 0; width: 100%; height: 100%; \
               background: #1d2733; } \
        .gone { display: none; } \
        @keyframes from { from { opacity: 0; transform: translateX(56px); } } \
        .from { animation: from 220ms cubic-bezier(0.25, 1, 0.5, 1); } \
        .row { display: flex; align-items: center; gap: 12px; padding: 9px 11px; } \
        .row i { width: 52px; height: 52px; border-radius: 26px; background: #2f80ed; } \
        .words { display: flex; flex-direction: column; } \
        .words span { font-size: 14px; color: #6b7280; } \
        .bar { position: fixed; right: 16px; bottom: 8px; left: 16px; height: 56px; \
               border-radius: 28px; background: #2a3644; }";
    document.add_stylesheet(sheet).unwrap();
    document
}
