//! Letters and pictures from the fonts a folder has, behind the built-in
//! ones (`tests/more`: a few of Noto's glyphs).

use std::path::Path;

use bek_render::{Align, Canvas, Color, FontWeight, Fonts, TextStyle};

const FOLDER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/more");
const WEIGHTS: [FontWeight; 4] =
    [FontWeight::Regular, FontWeight::Medium, FontWeight::SemiBold, FontWeight::Bold];

/// `text` drawn in black on white, in a size of 40 pixels.
fn drawn(fonts: &mut Fonts, text: &str, weight: FontWeight, alpha: u8) -> Canvas {
    let mut canvas = Canvas::new(200, 60);
    canvas.clear(Color::WHITE);
    let style = TextStyle::new(40.0, weight, Color::BLACK.with_alpha(alpha));
    canvas.text(fonts, text, style, (10.0, 45.0), Align::Left);
    canvas
}

/// The most two channels of one of its pixels are apart: none in a drawing
/// of greys.
fn colourful(canvas: &Canvas) -> u8 {
    let (pixels, _) = canvas.rgba().as_chunks::<4>();
    let apart =
        |[red, green, blue, _]: &[u8; 4]| red.max(green).max(blue) - red.min(green).min(blue);
    pixels.iter().map(apart).max().unwrap_or(0)
}

fn with_more() -> Fonts {
    let mut fonts = Fonts::new();
    fonts.more_in(FOLDER);
    fonts
}

#[test]
fn an_emoji_is_drawn_in_its_own_colours_in_every_weight() {
    let mut fonts = with_more();
    for weight in WEIGHTS {
        let canvas = drawn(&mut fonts, "Ha 😀", weight, 255);
        assert!(colourful(&canvas) > 150, "{weight:?}: {}", colourful(&canvas));
        // Beside the letters it is no higher than their line.
        assert!(canvas.rgba()[..200 * 4 * 4].iter().all(|channel| *channel == 255));
    }
    let heart = drawn(&mut fonts, "❤️", FontWeight::Regular, 255);
    assert!(colourful(&heart) > 150, "red, though a letter's font may have one in black");
    let faint = colourful(&drawn(&mut fonts, "😀", FontWeight::Regular, 100));
    assert!((40..130).contains(&faint), "as opaque as its text: {faint}");
}

#[test]
fn a_letter_of_no_built_in_font_is_drawn_from_the_folder() {
    let mut without = Fonts::new();
    let style = TextStyle::new(40.0, FontWeight::Bold, Color::BLACK);
    // As a site writes its title: three boxes without the folder.
    let boxes = drawn(&mut without, "𝗗𝗲𝘃", FontWeight::Bold, 255);
    let letters = drawn(&mut with_more(), "𝗗𝗲𝘃", FontWeight::Bold, 255);
    assert_ne!(boxes.rgba(), letters.rgba(), "no boxes");
    let plain = without.width("Dev", style);
    let bold = with_more().width("𝗗𝗲𝘃", style);
    assert!((bold - plain).abs() < plain * 0.2, "as wide as letters are: {bold}, {plain}");
}

#[test]
fn a_folder_that_comes_later_is_read_then() {
    let folder = std::env::temp_dir().join(format!("bek-render-more-{}", std::process::id()));
    let mut fonts = Fonts::new();
    fonts.more_in(&folder);
    assert_eq!(colourful(&drawn(&mut fonts, "😀", FontWeight::Regular, 255)), 0);
    std::fs::create_dir_all(&folder).expect("a folder");
    let font = "NotoColorEmoji-few.ttf";
    std::fs::copy(Path::new(FOLDER).join(font), folder.join(font)).expect("its font");
    // Another text: the first is kept as it was laid out.
    let there = colourful(&drawn(&mut fonts, "Ha 😀", FontWeight::Regular, 255));
    std::fs::remove_dir_all(&folder).expect("removed");
    assert!(there > 150, "{there}");
}
