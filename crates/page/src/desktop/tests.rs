use super::*;
use crate::{Images, dom, draw};
use render::Canvas;

const PAGE: &str = "<button id='one'>One</button>\
    <x-row id='row'><x-text>Sound</x-text><input id='switch' type='checkbox' switch></x-row>\
    <input id='field' type='text'><button id='off' disabled>Off</button>\
    <div id='gap'></div><button id='last'>Last</button>";
const SHEET: &str = "body { margin: 0; } button, x-row { height: 40px; } #gap { height: 900px; } \
    #one:hover { background: #ff0000; }";

fn viewport() -> Viewport {
    Viewport { hover: true, ..Viewport::new(Rect::new(0.0, 0.0, 300.0, 400.0), false) }
}

fn shown() -> (Document, Desktop, Fonts) {
    let mut document = Document::new();
    document.set_markup(dom::ROOT, PAGE).unwrap().unwrap();
    document.add_stylesheet(SHEET).unwrap();
    let desktop = Desktop::begin(&mut document).unwrap();
    let mut fonts = Fonts::new();
    drawn(&mut document, &mut fonts);
    (document, desktop, fonts)
}

fn drawn(document: &mut Document, fonts: &mut Fonts) -> Canvas {
    let mut canvas = Canvas::new(300, 400);
    draw(document, viewport(), &mut canvas, fonts, &Images::default());
    canvas
}

fn id(document: &Document, name: &str) -> NodeId {
    document.element_by_id(name).unwrap()
}

#[test]
fn the_sheet_of_a_computer_is_read_whole() {
    assert_eq!(css::parse(LOOK).warnings, Vec::<String>::new());
}

#[test]
fn tab_goes_through_what_takes_a_tap_and_round() {
    let (mut document, mut desktop, _) = shown();
    let expected = ["one", "switch", "field", "last", "one"].map(|name| id(&document, name));
    for node in expected {
        assert!(desktop.step(&mut document, viewport(), Step::Next));
        assert_eq!(desktop.on(), Some(node));
    }
    assert!(desktop.step(&mut document, viewport(), Step::Before));
    assert_eq!(desktop.on(), Some(id(&document, "last")));
}

#[test]
fn what_is_out_of_sight_is_scrolled_to_as_the_keyboard_comes_to_it() {
    let (mut document, mut desktop, mut fonts) = shown();
    desktop.step(&mut document, viewport(), Step::Before);
    drawn(&mut document, &mut fonts);
    let last = id(&document, "last");
    let place = crate::on_screen(&document, last, viewport()).unwrap();
    assert!(place.bottom() <= 400.0, "{place:?}");
}

#[test]
fn a_ring_is_round_what_the_keyboard_is_on_and_gone_as_it_leaves() {
    let (mut document, mut desktop, mut fonts) = shown();
    let bare = drawn(&mut document, &mut fonts);
    desktop.step(&mut document, viewport(), Step::Next);
    let ringed = drawn(&mut document, &mut fonts);
    assert_ne!(bare.rgba(), ringed.rgba());
    desktop.leave(&mut document);
    document.focused = None;
    assert_eq!(bare.rgba(), drawn(&mut document, &mut fonts).rgba());
}

#[test]
fn enter_acts_on_a_switch_and_not_on_a_field() {
    let (mut document, mut desktop, _) = shown();
    desktop.step(&mut document, viewport(), Step::Next);
    desktop.step(&mut document, viewport(), Step::Next);
    assert!(desktop.press(&mut document));
    assert_eq!(document.value(id(&document, "switch")), "true");
    desktop.step(&mut document, viewport(), Step::Next);
    assert!(!desktop.press(&mut document), "what is typed in a field is its own");
}

#[test]
fn what_the_pointer_is_over_is_hovered_and_says_what_a_click_does() {
    let (mut document, _, mut fonts) = shown();
    let (changed, pointer) = hover(&mut document, viewport(), &mut fonts, Some((20.0, 20.0)));
    assert_eq!((changed, pointer), (true, Pointer::Hand));
    let canvas = drawn(&mut document, &mut fonts);
    assert_eq!(canvas.pixel(20, 4), Some(render::Color::rgb(0xFF_00_00)));
    let (changed, _) = hover(&mut document, viewport(), &mut fonts, Some((21.0, 20.0)));
    assert!(!changed, "still over it");
    let (changed, pointer) = hover(&mut document, viewport(), &mut fonts, None);
    assert_eq!((changed, pointer), (true, Pointer::Arrow));
}

#[test]
fn a_page_made_for_a_phone_is_in_the_middle_of_a_wide_window() {
    let window = Rect::new(0.0, 0.0, 1600.0, 900.0);
    assert_eq!(column(window, 1.0, false), Rect::new(440.0, 0.0, 720.0, 900.0));
    assert_eq!(column(window, 2.0, false), Rect::new(80.0, 0.0, 1440.0, 900.0));
    assert_eq!(column(window, 1.0, true), window);
    let narrow = Rect::new(0.0, 0.0, 412.0, 892.0);
    assert_eq!(column(narrow, 1.0, false), narrow);
}

#[test]
fn a_page_is_made_wide_by_a_rule_for_wide_windows_only() {
    assert!(is_made_wide("@media (min-width: 900px) { x-page { display: grid; } }"));
    let phone = "@media (max-width: 380px) { p { margin: 0; } } \
                 @media (prefers-color-scheme: dark) { p { color: #fff; } } p { margin: 1px; }";
    assert!(!is_made_wide(phone));
}

#[test]
fn a_page_over_a_clear_ground_is_drawn_again_as_it_is_drawn_whole() {
    let clear = render::Color::rgb(0).with_alpha(0);
    let (mut document, _, mut fonts) = shown();
    let images = Images::default();
    let (mut kept, mut whole) = (Canvas::new(300, 400), Canvas::new(300, 400));
    let mut drawn = crate::Drawn::default();
    for at in [None, Some((20.0, 20.0)), None] {
        hover(&mut document, viewport(), &mut fonts, at);
        drawn.draw(&mut document, viewport(), (&mut kept, &mut fonts, &images), None, clear);
        let parts = (&mut whole, &mut fonts, &images);
        crate::Drawn::default().draw(&mut document, viewport(), parts, None, clear);
        let same = kept.rgba() == whole.rgba();
        assert!(same, "{at:?}");
    }
    assert_eq!(whole.pixel(150, 399).map(|pixel| pixel.alpha), Some(0), "nothing there");
}
