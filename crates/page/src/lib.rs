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
mod images;
mod painter;
pub mod reading;
mod ripple;
mod slide;
mod text;

pub use again::{Change, Drawn};
/// The element tree an app builds and edits through the `dom` interface.
pub use bek_dom as dom;
pub use drag::{Drag, Way};
pub use edit::{Ability, Action, BLINK, Editor, End, Ends, Erase, Motion};
pub use flick::Flick;
pub use images::Images;
pub use ripple::{Ripple, control_at};

use bek_dom::css::Env;
use bek_dom::style::Position;
use bek_dom::{Document, NodeId};
use render::{Canvas, Fonts, Rect};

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
    paint(document, viewport, (canvas, fonts, images), Some((editor, now)));
}

fn paint(
    document: &mut Document,
    viewport: Viewport,
    (canvas, fonts, images): (&mut Canvas, &mut Fonts, &Images),
    editor: Option<(&mut Editor, std::time::Instant)>,
) {
    lay_out(document, viewport, fonts, images);
    let items = again::listed(document, viewport.factor());
    canvas.push_clip(viewport.rect);
    let origin = (viewport.rect.x, viewport.rect.y);
    let scale = viewport.factor();
    let mut painter = Painter { canvas, fonts, images, origin, scale, editor };
    painter.items(&items, viewport);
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
/// is for that. Whether it was: then the finger's lift is no tap.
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
            let place = on_screen(document, id, viewport).map_or(at, |place| (place.x, place.y));
            let scale = viewport.factor();
            document.dispatch("hold", id, "", (at.0 - place.0) / scale, (at.1 - place.1) / scale);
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
/// moved by every container around it that is scrolled, as far as that
/// one can scroll; but not by those around a fixed one (it or one around
/// it), which stays where it is as they scroll, as it is drawn.
#[must_use]
pub fn on_screen(document: &Document, id: NodeId, viewport: Viewport) -> Option<Rect> {
    let layout = document.last_layout()?;
    let box_ = layout.rect_of(id)?;
    let (mut left, mut top) = (box_.x, box_.y);
    let fixed = |id| {
        document.scrolls_root()
            && document.computed(id).is_some_and(|style| style.position == Position::Fixed)
    };
    let mut around = (!fixed(id)).then(|| document.parent(id)).flatten();
    while let Some(container) = around {
        if let Some(&(sx, sy)) = document.scroll.get(&container) {
            let (most_x, most_y) = document.max_scroll(container);
            left -= sx.clamp(0.0, most_x);
            top -= sy.clamp(0.0, most_y);
        }
        around = (!fixed(container)).then(|| document.parent(container)).flatten();
    }
    let scale = viewport.factor();
    let (x, y) = (viewport.rect.x + left * scale, viewport.rect.y + top * scale);
    Some(Rect::new(x, y, box_.w * scale, box_.h * scale))
}

/// Scrolls what is under a place on the screen by `(dx, dy)` of the
/// screen's pixels; whether anything moved.
pub fn scroll_at(
    document: &mut Document,
    viewport: Viewport,
    (x, y): (f32, f32),
    (dx, dy): (f32, f32),
) -> bool {
    let (x, y) = viewport.to_page(x, y);
    let scale = viewport.factor();
    document.scroll_at(x, y, dx / scale, dy / scale)
}

fn lay_out(document: &mut Document, viewport: Viewport, fonts: &mut Fonts, images: &Images) {
    // The page scrolls within its viewport, as a browser's does: what it
    // holds past the screen's foot is scrolled to, and what is fixed stays.
    document.set_scroll_root(true);
    let measure = Measure::new(fonts);
    document.layout(&viewport.env(), &measure, &|handle| images.size(handle));
    start_at_ends(document);
    // The keyboard let go of a control hidden with it in it, as a
    // browser's: a page that hides the form it was typed in.
    if let Some(focused) = document.focused
        && document.last_layout().is_some_and(|layout| layout.rect_of(focused).is_none())
    {
        document.user_blur(focused);
    }
    let seen = viewport.env().height;
    if scroll_to(document, "data-scroll-top", None)
        | scroll_to(document, "data-scroll-middle", Some(seen))
    {
        document.layout(&viewport.env(), &measure, &|handle| images.size(handle));
    }
}

/// The elements an app asked to see at the top of what scrolls them
/// (`data-scroll-top`, a list's first contact of a letter), or in its
/// middle (`data-scroll-middle`, the choice made, among a list's), put
/// there: the nearest container around each that scrolls up and down, else
/// the page, as tall as `page` when it is in the middle. Once: the
/// attribute is taken away, and an app that asks again gives it anew.
/// Whether there were any.
fn scroll_to(document: &mut Document, attribute: &str, page: Option<f32>) -> bool {
    let asked = document.query_all(dom::ROOT, &format!("[{attribute}]"));
    for &element in &asked {
        let _ = document.remove_attribute(element, attribute);
        let Some(layout) = document.last_layout() else {
            break;
        };
        let Some(target) = layout.rect_of(element) else {
            continue;
        };
        let mut around = document.parent(element);
        let container = loop {
            match around {
                Some(id) if id != dom::ROOT && document.max_scroll(id).1 <= 0.0 => {
                    around = document.parent(id);
                }
                Some(id) => break id,
                None => break dom::ROOT,
            }
        };
        let (top, tall) = if container == dom::ROOT {
            (0.0, page.unwrap_or(0.0))
        } else {
            layout.rect_of(container).map_or((0.0, 0.0), |rect| (rect.y, rect.h))
        };
        let above = page.map_or(0.0, |_| (tall - target.h).max(0.0) / 2.0);
        let left = document.scroll.get(&container).map_or(0.0, |scroll| scroll.0);
        let most = document.max_scroll(container).1;
        document.scroll.insert(container, (left, (target.y - top - above).clamp(0.0, most)));
    }
    !asked.is_empty()
}

/// The scroll containers that begin at their end (`data-scroll="end"`, a
/// conversation's messages) scrolled there as they first show: past the
/// end, which drawing holds to the end, so that they stay there as what is
/// in them grows, until a finger scrolls them.
fn start_at_ends(document: &mut Document) {
    for element in document.query_all(dom::ROOT, "[data-scroll=end]") {
        document.scroll.entry(element).or_insert((0.0, f32::MAX));
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use super::*;
    use render::Color;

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
    fn an_element_asked_for_is_scrolled_to_the_top_of_its_list_once() {
        let mut document = Document::new();
        let rows = (0..20).fold(String::new(), |mut rows, row| {
            let _ = write!(rows, "<p id='r{row}'>{row}</p>");
            rows
        });
        let markup = format!("<h1>Title</h1><div id='list'>{rows}</div>");
        document.set_markup(dom::ROOT, &markup).unwrap().unwrap();
        let sheet = "body { margin: 0; } h1 { height: 50px; margin: 0; } \
                     #list { height: 100px; overflow-y: auto; } p { height: 20px; margin: 0; }";
        document.add_stylesheet(sheet).unwrap();
        let list = document.element_by_id("list").unwrap();
        let (fonts, images) = (&mut Fonts::new(), &Images::default());
        let canvas = &mut Canvas::new(240, 340);
        let row = document.element_by_id("r7").unwrap();
        document.set_attribute(row, "data-scroll-top", "1").unwrap();
        draw(&mut document, viewport(), canvas, fonts, images);
        assert_eq!(document.scroll.get(&list), Some(&(0.0, 140.0)), "7 rows of 20 down");
        assert!(
            document
                .node(row)
                .and_then(|row| row.element())
                .is_some_and(|row| row.attr("data-scroll-top").is_none())
        );
        scroll_at(&mut document, viewport(), (60.0, 100.0), (0.0, -100.0));
        draw(&mut document, viewport(), canvas, fonts, images);
        assert_eq!(document.scroll.get(&list), Some(&(0.0, 40.0)), "not again unless asked");
        let nineteenth = document.element_by_id("r19").unwrap();
        document.set_attribute(nineteenth, "data-scroll-top", "2").unwrap();
        draw(&mut document, viewport(), canvas, fonts, images);
        let end = document.max_scroll(list).1;
        assert_eq!(document.scroll.get(&list), Some(&(0.0, end)), "no further than its end");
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
    fn an_element_asked_for_is_scrolled_to_the_middle_of_its_list() {
        let mut document = Document::new();
        let rows = (0..20).fold(String::new(), |mut rows, row| {
            let _ = write!(rows, "<p id='r{row}'>{row}</p>");
            rows
        });
        let markup = format!("<h1>Title</h1><div id='list'>{rows}</div>");
        document.set_markup(dom::ROOT, &markup).unwrap().unwrap();
        let sheet = "body { margin: 0; } h1 { height: 50px; margin: 0; } \
                     #list { height: 100px; overflow-y: auto; } p { height: 20px; margin: 0; }";
        document.add_stylesheet(sheet).unwrap();
        let list = document.element_by_id("list").unwrap();
        let (fonts, images) = (&mut Fonts::new(), &Images::default());
        let canvas = &mut Canvas::new(240, 340);
        let tenth = document.element_by_id("r10").unwrap();
        document.set_attribute(tenth, "data-scroll-middle", "").unwrap();
        draw(&mut document, viewport(), canvas, fonts, images);
        assert_eq!(document.scroll.get(&list), Some(&(0.0, 160.0)), "two rows above it seen");
        let first = document.element_by_id("r1").unwrap();
        document.set_attribute(first, "data-scroll-middle", "").unwrap();
        draw(&mut document, viewport(), canvas, fonts, images);
        assert_eq!(document.scroll.get(&list), Some(&(0.0, 0.0)), "no higher than its top");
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
    fn a_list_that_begins_at_its_end_shows_its_last_rows() {
        let mut document = Document::new();
        let rows = (0..30).fold(String::new(), |mut rows, row| {
            let _ = write!(rows, "<p id='r{row}'>{row}</p>");
            rows
        });
        let markup = format!("<div id='list' data-scroll='end'>{rows}</div>");
        document.set_markup(dom::ROOT, &markup).unwrap().unwrap();
        let sheet = "body { margin: 0; } #list { height: 100px; overflow-y: auto; } \
                     p { height: 20px; margin: 0; }";
        document.add_stylesheet(sheet).unwrap();
        let mut canvas = Canvas::new(240, 340);
        draw(&mut document, viewport(), &mut canvas, &mut Fonts::new(), &Images::default());
        let last = document.element_by_id("r29");
        let first = document.element_by_id("r0");
        let mut fonts = Fonts::new();
        assert_eq!(element_at(&mut document, viewport(), &mut fonts, (50.0, 110.0)), last);
        assert_ne!(element_at(&mut document, viewport(), &mut fonts, (50.0, 30.0)), first);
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
        images.insert(render::Bitmap::from_rgba(195, 260, vec![255; 195 * 260 * 4]).unwrap());
        let (mut canvas, mut fonts) = (Canvas::new(200, 100), Fonts::new());
        let viewport = Viewport::new(Rect::new(0.0, 0.0, 200.0, 100.0), false);
        draw(&mut document, viewport, &mut canvas, &mut fonts, &images);
        scroll_at(&mut document, viewport, (50.0, 40.0), (9000.0, 0.0));
        scroll_at(&mut document, viewport, (50.0, 40.0), (0.0, 9000.0));
        assert_eq!(document.scroll.get(&strip), Some(&(100.0, 0.0)), "5 of 60, less 200");
        assert_eq!(document.scroll.get(&page), Some(&(0.0, 60.0)), "2 of 80, less 100");
    }
}
