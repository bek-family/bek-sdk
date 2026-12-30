//! An app's page as the system shows it: its element tree, styled by its
//! CSS and laid out by bek-host's DOM, drawn with `render`; the element a
//! tap lands on, and its ripple; scrolling, and swiping.

mod again;
mod bounds;
mod color;
mod controls;
mod drag;
mod edit;
mod flick;
mod glide;
mod images;
mod layers;
mod list;
mod moves;
mod painter;
mod places;
pub mod reading;
mod ripple;
mod scrolling;
mod slide;
mod text;
mod turn;
mod under;
mod watching;

pub use again::{Change, Drawn};
/// The element tree an app builds and edits through the `dom` interface.
pub use bek_dom as dom;
pub use drag::{Drag, Way};
pub use edit::{Ability, Action, BLINK, Editor, End, Ends, Erase, Motion};
pub use flick::Flick;
pub use images::Images;
pub use list::Placed;
pub use moves::Moves;
pub use ripple::{Ripple, control_at};
pub use scrolling::scroll_at;

use bek_dom::css::Env;
use bek_dom::{Document, NodeId};
use render::{Canvas, Fonts, Rect};

use crate::layers::Layers;
use crate::list::List;
use crate::painter::Painter;
use crate::text::Measure;

/// Where on the screen a page is shown, and in which theme.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub rect: Rect,
    pub dark: bool,
    /// How many of the screen's pixels a pixel of the page's CSS is: 1 on
    /// the phone, 2 on a desktop's high-density screen, more as a page is zoomed
    /// in. The page is laid out in its own pixels and drawn in the screen's.
    pub scale: f32,
}

impl Viewport {
    /// A page shown at `rect` on the screen, a CSS pixel a pixel of it.
    #[must_use]
    pub fn new(rect: Rect, dark: bool) -> Self {
        Self { rect, dark, scale: 1.0 }
    }

    /// What the page's CSS sees: its size and theme, on a touch screen.
    #[must_use]
    pub fn env(self) -> Env {
        let scale = self.factor();
        let (width, height) = (self.rect.width / scale, self.rect.height / scale);
        Env { width, height, dark: self.dark, hover: false }
    }

    /// The scale, never 0 or less: a page cannot be drawn smaller than
    /// nothing.
    #[must_use]
    pub fn factor(self) -> f32 {
        if self.scale > 0.0 { self.scale } else { 1.0 }
    }

    /// A box of the page's at its place on the screen, as large as it is
    /// there.
    fn place(self, rect: &bek_dom::layout::Rect) -> Rect {
        let scale = self.factor();
        let (x, y) = (self.rect.x + rect.x * scale, self.rect.y + rect.y * scale);
        Rect::new(x, y, rect.w * scale, rect.h * scale)
    }

    /// A place on the screen as a place on the page.
    fn to_page(self, x: f32, y: f32) -> (f32, f32) {
        let scale = self.factor();
        ((x - self.rect.x) / scale, (y - self.rect.y) / scale)
    }
}

/// The page laid out for its viewport and drawn there, within it.
pub fn draw(
    document: &mut Document,
    viewport: Viewport,
    canvas: &mut Canvas,
    fonts: &mut Fonts,
    images: &Images,
) {
    paint(document, viewport, (canvas, fonts, images), None);
}

/// The page drawn as [`draw`] draws it, the field in focus with the
/// caret and the selection of `editor` as they are at `now`.
pub fn draw_editing(
    document: &mut Document,
    viewport: Viewport,
    (canvas, fonts, images): (&mut Canvas, &mut Fonts, &Images),
    editor: &mut Editor,
    now: std::time::Instant,
) {
    editor.follow(document, now);
    editor.tell(document);
    paint(document, viewport, (canvas, fonts, images), Some((editor, now)));
}

fn paint(
    document: &mut Document,
    viewport: Viewport,
    (canvas, fonts, images): (&mut Canvas, &mut Fonts, &Images),
    editor: Option<(&mut Editor, std::time::Instant)>,
) {
    lay_out(document, viewport, fonts, images);
    let list = List::of(document, viewport, images);
    canvas.push_clip(viewport.rect);
    let origin = (viewport.rect.x, viewport.rect.y);
    let scale = viewport.factor();
    let layers = &mut Layers::default();
    let (under, waiting) = (None, Vec::new());
    let mut painter =
        Painter { canvas, fonts, images, layers, origin, scale, editor, under, waiting };
    painter.items(list.all());
    painter.canvas.pop_clip();
}

/// The element under a place on the screen, by the page's last layout.
pub fn element_at(
    document: &mut Document,
    viewport: Viewport,
    fonts: &mut Fonts,
    (x, y): (f32, f32),
) -> Option<NodeId> {
    let (x, y) = viewport.to_page(x, y);
    document.hit(&Measure::new(fonts), x, y)
}

/// A tap at a place on the screen: the element under it clicked, as a
/// browser clicks it, and what listens for that told where on it; a slider
/// set to where it was tapped. Whether there was one.
pub fn tap(document: &mut Document, viewport: Viewport, fonts: &mut Fonts, at: (f32, f32)) -> bool {
    let (x, y) = viewport.to_page(at.0, at.1);
    let Some(element) = document.hit(&Measure::new(fonts), x, y) else {
        return false;
    };
    if !slide::slide(document, element, x, true) {
        // A row of a switch taps its switch, wherever it is tapped.
        let element = match row_switch(document, element) {
            Some((_, switch)) => switch,
            None => element,
        };
        let told = drag::listening(document, element, "click");
        let place = told.and_then(|told| on_screen(document, told, viewport));
        let (left, top) = place.map_or(at, |place| (place.x, place.y));
        let scale = viewport.factor();
        document.click(element, (at.0 - left) / scale, (at.1 - top) / scale);
    }
    true
}

/// The row a tap on `element` is on and the switch it is for, when the row
/// holds one switch and takes no tap of its own (a Bek UI `x-row` of a
/// setting): the row is its switch's label, as a phone's settings have it,
/// and ripples as one. None on a field or a choice, on what listens for
/// taps itself, or on a row of no switch or of several.
pub(crate) fn row_switch(document: &Document, element: NodeId) -> Option<(NodeId, NodeId)> {
    let mut at = Some(element);
    while let Some(id) = at {
        if drag::listens(document, id, "click") {
            return None;
        }
        let tag = document.node(id).and_then(bek_dom::Node::element);
        if let Some(tag) = tag {
            if tag.is_field() || tag.is_select() || tag.is_radio() {
                return None;
            }
            if tag.tag == "x-row" {
                let inputs = document.query_all(id, "input").into_iter();
                let is_switch = |input: &NodeId| {
                    let input = document.node(*input).and_then(bek_dom::Node::element);
                    input.is_some_and(bek_dom::Element::is_checkbox)
                };
                let switches: Vec<NodeId> = inputs.filter(is_switch).collect();
                return match switches.as_slice() {
                    [switch] => Some((id, *switch)),
                    _ => None,
                };
            }
        }
        at = document.parent(id);
    }
    None
}

/// A finger held on a place on the screen: the nearest of what is under it
/// that listens for a click or for that (`hold`), told where on it, if it
/// is for that, and where it is itself as the page is scrolled: its left,
/// its top, its width and its height, in the page's pixels. Whether it was:
/// then the finger's lift is no tap.
pub fn hold(
    document: &mut Document,
    viewport: Viewport,
    fonts: &mut Fonts,
    at: (f32, f32),
) -> bool {
    let mut under = element_at(document, viewport, fonts, at);
    while let Some(id) = under {
        let listens = |kind: &str| drag::listens(document, id, kind);
        if listens("hold") {
            let scale = viewport.factor();
            let place = on_screen(document, id, viewport);
            let place = place.unwrap_or(Rect::new(at.0, at.1, 0.0, 0.0));
            let (left, top) = viewport.to_page(place.x, place.y);
            let seen = format!("{left} {top} {} {}", place.width / scale, place.height / scale);
            let (x, y) = ((at.0 - place.x) / scale, (at.1 - place.y) / scale);
            document.dispatch("hold", id, &seen, x, y);
            return true;
        }
        if listens("click") {
            return false;
        }
        under = document.parent(id);
    }
    false
}

/// The phone's Back given to the page, if it listens for it on its root:
/// whether it did. A page that does not is left by Back.
pub fn back(document: &mut Document) -> bool {
    let listens = document
        .node(dom::ROOT)
        .and_then(dom::Node::element)
        .is_some_and(|root| root.listeners.iter().any(|kind| kind == "back"));
    if listens {
        document.dispatch("back", dom::ROOT, "", 0.0, 0.0);
    }
    listens
}

/// The page's buttons by their words, each with the middle of its box on
/// the screen, by the last layout: what a test taps.
#[must_use]
pub fn buttons(document: &Document, viewport: Viewport) -> Vec<(String, (f32, f32))> {
    let Some(layout) = document.last_layout() else {
        return Vec::new();
    };
    document
        .query_all(dom::ROOT, "button")
        .into_iter()
        .filter_map(|button| {
            let rect = layout.rect_of(button)?;
            let scale = viewport.factor();
            let middle = (
                viewport.rect.x + (rect.x + rect.w / 2.0) * scale,
                viewport.rect.y + (rect.y + rect.h / 2.0) * scale,
            );
            Some((document.text_content(button).trim().to_owned(), middle))
        })
        .collect()
}

/// An element's box where it is shown on the screen, by the last layout:
/// moved by every container around it that is scrolled, as it is drawn; but
/// one that is fixed, or kept in sight (`sticky`), is where it is kept.
#[must_use]
pub fn on_screen(document: &Document, id: NodeId, viewport: Viewport) -> Option<Rect> {
    let box_ = document.seen_at(id)?;
    let scale = viewport.factor();
    let (x, y) = (viewport.rect.x + box_.x * scale, viewport.rect.y + box_.y * scale);
    Some(Rect::new(x, y, box_.w * scale, box_.h * scale))
}

fn lay_out(document: &mut Document, viewport: Viewport, fonts: &mut Fonts, images: &Images) {
    // The page scrolls within its viewport, as a browser's does: what it
    // holds past the screen's foot is scrolled to, and what is fixed stays.
    document.set_scroll_root(true);
    let held = scrolling::Held::of(document, viewport.factor());
    let measure = Measure::new(fonts);
    document.layout(&viewport.env(), &measure, &|handle| images.size(handle));
    held.again(document);
    // The keyboard let go of a control hidden with it in it, as a
    // browser's: a page that hides the form it was typed in.
    if let Some(focused) = document.focused
        && document.last_layout().is_some_and(|layout| layout.rect_of(focused).is_none())
    {
        document.user_blur(focused);
    }
    if scrolling::to_asked(document, viewport.env().height) {
        document.layout(&viewport.env(), &measure, &|handle| images.size(handle));
    }
    watching::tell(document, viewport);
}

#[cfg(test)]
mod tests {
    use super::*;
    use render::{Bitmap, Color};

    /// A page of one red box 100 pixels high, and a button under it.
    fn document() -> Document {
        let mut document = Document::new();
        let markup = "<div id='box'></div><button id='go'>Go</button>";
        document.set_markup(dom::ROOT, markup).unwrap().unwrap();
        let sheet = "body { margin: 0; } #box { height: 100px; background: #ff0000; } \
                     button { height: 40px; width: 100%; }";
        document.add_stylesheet(sheet).unwrap();
        document
    }

    fn viewport() -> Viewport {
        Viewport::new(Rect::new(10.0, 20.0, 200.0, 300.0), false)
    }

    #[test]
    fn a_row_of_a_switch_is_its_label_and_a_row_that_listens_is_not() {
        let mut document = Document::new();
        let markup = "<x-row id='row'><b id='name'>Wi-Fi</b><input id='switch' type='checkbox' switch></x-row>\
                      <x-row id='link'><b id='other'>More</b><input type='checkbox'></x-row>";
        document.set_markup(dom::ROOT, markup).unwrap().unwrap();
        let sheet = "body { margin: 0; } x-row { display: flex; height: 50px; } \
                     b { width: 120px; } input { width: 40px; height: 20px; }";
        document.add_stylesheet(sheet).unwrap();
        let [row, name, switch, link, other] = ["row", "name", "switch", "link", "other"]
            .map(|id| document.element_by_id(id).unwrap());
        document.listen(link, "click").unwrap();
        assert_eq!(row_switch(&document, name), Some((row, switch)));
        assert_eq!(row_switch(&document, switch), Some((row, switch)));
        assert_eq!(row_switch(&document, other), None, "the row takes its tap itself");
        let viewport = Viewport::new(Rect::new(0.0, 0.0, 200.0, 100.0), false);
        let mut fonts = Fonts::new();
        draw(&mut document, viewport, &mut Canvas::new(200, 100), &mut fonts, &Images::default());
        assert!(tap(&mut document, viewport, &mut fonts, (20.0, 25.0)));
        assert_eq!(document.value(switch), "true", "a tap on its name turns it on");
    }

    #[test]
    fn a_page_is_drawn_inside_its_viewport_only() {
        let mut document = document();
        let mut canvas = Canvas::new(240, 340);
        canvas.clear(Color::BLACK);
        draw(&mut document, viewport(), &mut canvas, &mut Fonts::new(), &Images::default());
        assert_eq!(canvas.pixel(50, 70), Some(Color::rgb(0xFF_00_00)));
        assert_eq!(canvas.pixel(5, 70), Some(Color::BLACK));
    }

    #[test]
    fn a_page_drawn_at_twice_its_scale_is_twice_as_large_and_found_where_drawn() {
        let mut document = document();
        let viewport =
            Viewport { scale: 2.0, ..Viewport::new(Rect::new(0.0, 0.0, 400.0, 600.0), false) };
        assert_eq!((viewport.env().width, viewport.env().height), (200.0, 300.0));
        let mut canvas = Canvas::new(400, 600);
        canvas.clear(Color::BLACK);
        draw(&mut document, viewport, &mut canvas, &mut Fonts::new(), &Images::default());
        assert_eq!(canvas.pixel(300, 190), Some(Color::rgb(0xFF_00_00)), "100 pixels drawn 200");
        assert_ne!(canvas.pixel(300, 210), Some(Color::rgb(0xFF_00_00)));
        let go = document.element_by_id("go").unwrap();
        let laid = document.last_layout().and_then(|layout| layout.rect_of(go)).unwrap();
        let expected = Rect::new(0.0, 200.0, 400.0, laid.h * 2.0);
        assert_eq!(on_screen(&document, go, viewport), Some(expected), "twice its box");
        let fonts = &mut Fonts::new();
        assert_eq!(element_at(&mut document, viewport, fonts, (300.0, 240.0)), Some(go));
    }

    #[test]
    fn a_control_hidden_with_the_keyboard_in_it_lets_it_go() {
        let mut document = Document::new();
        let markup = "<section id='form'><input id='field' type='text'></section>";
        document.set_markup(dom::ROOT, markup).unwrap().unwrap();
        document.add_stylesheet(".hidden { display: none; }").unwrap();
        let (form, field) =
            (document.element_by_id("form").unwrap(), document.element_by_id("field").unwrap());
        let (fonts, images) = (&mut Fonts::new(), &Images::default());
        let canvas = &mut Canvas::new(240, 340);
        document.user_focus(field);
        draw(&mut document, viewport(), canvas, fonts, images);
        assert_eq!(document.focused, Some(field), "shown, it keeps it");
        document.set_attribute(form, "class", "hidden").unwrap();
        draw(&mut document, viewport(), canvas, fonts, images);
        assert_eq!(document.focused, None);
    }

    #[test]
    fn a_page_taller_than_its_viewport_scrolls_and_what_is_fixed_stays() {
        let mut document = Document::new();
        document
            .set_markup(dom::ROOT, "<div id='tall'></div><div id='pin'></div>")
            .unwrap()
            .unwrap();
        let sheet = "body { margin: 0; } #tall { height: 1000px; background: #ff0000; } \
                     #pin { position: fixed; left: 0; bottom: 0; width: 50px; height: 20px; \
                     background: #0000ff; }";
        document.add_stylesheet(sheet).unwrap();
        let viewport = Viewport::new(Rect::new(0.0, 0.0, 200.0, 300.0), false);
        let (mut canvas, mut fonts) = (Canvas::new(200, 300), Fonts::new());
        draw(&mut document, viewport, &mut canvas, &mut fonts, &Images::default());
        assert_eq!(canvas.pixel(10, 290), Some(Color::rgb(0x00_00_FF)), "at the screen's foot");
        assert!(scroll_at(&mut document, viewport, (100.0, 100.0), (0.0, 500.0)));
        assert!(scroll_at(&mut document, viewport, (100.0, 100.0), (0.0, 5000.0)), "to the end");
        draw(&mut document, viewport, &mut canvas, &mut fonts, &Images::default());
        assert_eq!(document.scroll.get(&dom::ROOT), Some(&(0.0, 700.0)), "no further than its end");
        assert_eq!(canvas.pixel(10, 290), Some(Color::rgb(0x00_00_FF)), "the fixed box stays");
        assert_eq!(canvas.pixel(100, 100), Some(Color::rgb(0xFF_00_00)));
    }

    #[test]
    fn a_long_number_goes_on_the_next_line_and_a_wide_box_takes_no_page_aside() {
        let mut document = Document::new();
        let markup = "<div id='number'>64654545466465454546646545454664654545466465454546</div>\
                      <div id='wide'></div>";
        document.set_markup(dom::ROOT, markup).unwrap().unwrap();
        let sheet = "body { margin: 0; } #wide { width: 500px; height: 20px; }";
        document.add_stylesheet(sheet).unwrap();
        let viewport = Viewport::new(Rect::new(0.0, 0.0, 200.0, 300.0), false);
        let fonts = &mut Fonts::new();
        lay_out(&mut document, viewport, fonts, &Images::default());
        let number = document.element_by_id("number").unwrap();
        let laid = document.last_layout().and_then(|layout| layout.rect_of(number));
        let height = laid.unwrap().h;
        assert!(height > 30.0, "more than a line: {height}");
        assert!(!scroll_at(&mut document, viewport, (100.0, 100.0), (50.0, 0.0)));
    }

    #[test]
    fn back_goes_to_a_page_that_listens_for_it_only() {
        let mut document = document();
        assert!(!back(&mut document));
        document.listen(dom::ROOT, "back").unwrap();
        assert!(back(&mut document));
        assert_eq!(document.take_events().len(), 1);
    }

    #[test]
    fn a_tap_clicks_what_is_under_it() {
        let mut document = document();
        let mut fonts = Fonts::new();
        let mut canvas = Canvas::new(240, 340);
        draw(&mut document, viewport(), &mut canvas, &mut fonts, &Images::default());
        let button = document.element_by_id("go").unwrap();
        document.listen(button, "click").unwrap();
        assert!(tap(&mut document, viewport(), &mut fonts, (100.0, 140.0)));
        let click = document.take_events().pop().unwrap();
        assert_eq!(click.target, button);
        // Where on the button, in the page's pixels.
        let corner = on_screen(&document, button, viewport()).unwrap();
        let scale = viewport().factor();
        let place = ((100.0 - corner.x) / scale, (140.0 - corner.y) / scale);
        assert_eq!((click.x, click.y), place);
    }

    #[test]
    fn a_finger_held_is_told_to_the_nearest_that_listens_unless_a_button_is_nearer() {
        let mut document = document();
        let mut fonts = Fonts::new();
        let mut canvas = Canvas::new(240, 340);
        draw(&mut document, viewport(), &mut canvas, &mut fonts, &Images::default());
        let mut held = |document: &mut Document| {
            let held = hold(document, viewport(), &mut fonts, (100.0, 140.0));
            (held, document.take_events().pop().map(|event| (event.kind, event.current)))
        };
        assert_eq!(held(&mut document), (false, None));
        document.listen(dom::ROOT, "hold").unwrap();
        assert_eq!(held(&mut document), (true, Some(("hold".to_owned(), dom::ROOT))));
        let button = document.element_by_id("go").unwrap();
        document.listen(button, "click").unwrap();
        assert_eq!(held(&mut document), (false, None));
        document.listen(button, "hold").unwrap();
        assert_eq!(held(&mut document), (true, Some(("hold".to_owned(), button))));
    }

    #[test]
    fn what_is_held_is_told_where_it_is_as_the_page_is_scrolled() {
        let mut document = document();
        document.add_stylesheet("#go { margin-bottom: 900px; }").unwrap();
        let (mut canvas, mut fonts) = (Canvas::new(500, 700), Fonts::new());
        let viewport =
            Viewport { scale: 2.0, ..Viewport::new(Rect::new(10.0, 20.0, 400.0, 600.0), false) };
        draw(&mut document, viewport, &mut canvas, &mut fonts, &Images::default());
        assert!(scroll_at(&mut document, viewport, (50.0, 50.0), (0.0, 60.0)));
        draw(&mut document, viewport, &mut canvas, &mut fonts, &Images::default());
        let red = document.element_by_id("box").unwrap();
        document.listen(red, "hold").unwrap();
        // 100 high, at the page's top, which is 30 out of sight.
        assert!(hold(&mut document, viewport, &mut fonts, (110.0, 100.0)));
        let held = document.take_events().pop().unwrap();
        assert_eq!((held.x, held.y, held.value.as_str()), (50.0, 70.0, "0 -30 200 100"));
    }

    #[test]
    fn buttons_are_listed_by_their_words_where_they_are() {
        let mut document = document();
        let mut fonts = Fonts::new();
        let mut canvas = Canvas::new(240, 340);
        draw(&mut document, viewport(), &mut canvas, &mut fonts, &Images::default());
        let buttons = buttons(&document, viewport());
        assert_eq!(buttons.len(), 1);
        let (words, middle) = buttons[0].clone();
        assert_eq!(words, "Go");
        let button = document.element_by_id("go");
        assert_eq!(element_at(&mut document, viewport(), &mut fonts, middle), button);
    }

    #[test]
    fn a_tap_lands_on_the_element_under_it() {
        let mut document = document();
        let mut fonts = Fonts::new();
        let mut canvas = Canvas::new(240, 340);
        draw(&mut document, viewport(), &mut canvas, &mut fonts, &Images::default());
        let button = document.element_by_id("go").unwrap();
        assert_eq!(element_at(&mut document, viewport(), &mut fonts, (100.0, 140.0)), Some(button));
        let red = document.element_by_id("box").unwrap();
        assert_eq!(element_at(&mut document, viewport(), &mut fonts, (100.0, 60.0)), Some(red));
    }

    #[test]
    fn a_strip_of_pictures_stops_at_its_last_one_and_the_page_at_its_foot() {
        let mut document = Document::new();
        let cards = "<p><img src='1'></p>".repeat(5);
        let markup = format!("<div id='page'><div id='strip'>{cards}</div><img src='1'></div>");
        document.set_markup(dom::ROOT, &markup).unwrap().unwrap();
        let sheet = "body { margin: 0; } #page { height: 100px; overflow-y: auto; } \
                     #strip { display: flex; overflow-x: auto; } \
                     p { width: 60px; margin: 0; flex-shrink: 0; } \
                     img { display: block; width: 60px; height: 80px; object-fit: cover; }";
        document.add_stylesheet(sheet).unwrap();
        let [page, strip] = ["page", "strip"].map(|id| document.element_by_id(id).unwrap());
        // Made for a screen of 3.25 pixels a pixel: far larger than its box.
        let mut images = Images::default();
        images.insert(Bitmap::from_rgba(195, 260, vec![255; 195 * 260 * 4]).unwrap());
        let (mut canvas, mut fonts) = (Canvas::new(200, 100), Fonts::new());
        let viewport = Viewport::new(Rect::new(0.0, 0.0, 200.0, 100.0), false);
        draw(&mut document, viewport, &mut canvas, &mut fonts, &images);
        scroll_at(&mut document, viewport, (50.0, 40.0), (9000.0, 0.0));
        scroll_at(&mut document, viewport, (50.0, 40.0), (0.0, 9000.0));
        assert_eq!(document.scroll.get(&strip), Some(&(100.0, 0.0)), "5 of 60, less 200");
        assert_eq!(document.scroll.get(&page), Some(&(0.0, 60.0)), "2 of 80, less 100");
    }

    #[test]
    fn a_view_left_clear_is_where_the_page_says_and_what_is_over_it_is_over_what_is_put_there() {
        let mut document = Document::new();
        let markup = "<div id='box'><img src='1'></div><p>over it</p>";
        document.set_markup(dom::ROOT, markup).unwrap().unwrap();
        let sheet = "body { margin: 0; } #box { overflow: hidden; height: 60px; } \
                     img { display: block; width: 100px; height: 90px; \
                           object-fit: cover; } \
                     p { position: absolute; left: 10px; top: 20px; margin: 0; \
                         color: #ffffff; background: #00000080; }";
        document.add_stylesheet(sheet).unwrap();
        let pixel = |at: u32| [(at % 50 * 5) as u8, (at / 50 * 2) as u8, 90, 255];
        let picture = Bitmap::from_rgba(50, 100, (0..5_000).flat_map(pixel).collect()).unwrap();
        let viewport = Viewport::new(Rect::new(20.0, 10.0, 100.0, 120.0), false);
        let mut drawn_with = |bitmap: Bitmap| {
            let mut images = Images::default();
            images.insert(bitmap);
            let (mut canvas, mut fonts) = (Canvas::new(140, 140), Fonts::new());
            let mut drawn = Drawn::default();
            let onto = (&mut canvas, &mut fonts, &images);
            drawn.draw(&mut document, viewport, onto, None, Color::WHITE);
            (canvas, drawn.place_of(1, &images))
        };
        let (whole, _) = drawn_with(picture.clone());
        let (mut clear, placed) = drawn_with(Bitmap::through(50, 100).unwrap());
        let Placed { picture: all, within } = placed.expect("it is seen as it is");
        assert_eq!(within, Rect::new(20.0, 10.0, 100.0, 60.0), "its box cuts it");
        assert_eq!((all.width, all.height), (100.0, 200.0), "it covers its own");
        assert_ne!(whole.rgba(), clear.rgba());
        clear.push_clip(within);
        clear.draw_bitmap_under(&picture, all);
        clear.pop_clip();
        let off = whole.rgba().iter().zip(clear.rgba()).map(|(a, b)| a.abs_diff(*b)).max();
        assert!(off <= Some(3), "{off:?}");
    }
}
