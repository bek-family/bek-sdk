//! What scrolls on a page: under a finger, to what an app asks to see, and
//! held where it is as what is in it changes.
//!
//! A list that begins at its end (`data-scroll="end"`, a conversation's
//! messages) keeps to it as more comes, however it came to be there: as it
//! first shows, by a finger, or as asked. Scrolled away from it, what is
//! seen of it stays where it is when what is above grows: earlier messages
//! loaded, a picture come.

use bek_dom::layout::Layout;
use bek_dom::style::Position;
use bek_dom::{Document, NodeId};

use crate::{Viewport, dom};

/// How far from its end, in the screen's pixels, a list is still at it:
/// less than the least a finger moves.
const AT_END: f32 = 0.5;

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

/// What is under a finger scrolled by it up or down: if it is to
/// (`data-scroll-blurs`), the keyboard is taken from the field that has it.
pub(crate) fn blur(document: &mut Document, under: Option<NodeId>) {
    let mut at = under;
    while let Some(id) = at {
        if document.get_attribute(id, "data-scroll-blurs").is_some() {
            if let Some(field) = document.focused {
                document.user_blur(field);
            }
            return;
        }
        at = document.parent(id);
    }
}

/// What an app asked to see scrolled to (`data-scroll-top`, at the top of
/// what scrolls it, a list's first contact of a letter; `data-scroll-middle`,
/// in its middle, the choice made among a list's), on a page `seen` high.
/// Whether it asked for anything.
pub(crate) fn to_asked(document: &mut Document, seen: f32) -> bool {
    let top = scroll_to(document, "data-scroll-top", None);
    scroll_to(document, "data-scroll-middle", Some(seen)) || top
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

/// The lists that keep their place, each with the first thing seen in it,
/// before the page is laid out anew.
pub(crate) struct Held(Vec<Seen>);

/// The first thing seen in a list, and how far under the list's top it is
/// before it is scrolled.
struct Seen {
    list: NodeId,
    first: NodeId,
    under: f32,
}

impl Held {
    /// As `document` was laid out last. A list that is at its end, or has
    /// not shown yet, holds nothing: it is scrolled past its end, which
    /// drawing holds to the end, and so stays there as more comes.
    pub(crate) fn of(document: &mut Document, scale: f32) -> Self {
        let lists = document.query_all(dom::ROOT, "[data-scroll=end]");
        Self(lists.into_iter().filter_map(|list| seen_in(document, list, scale)).collect())
    }

    /// What was seen put where it was, the page laid out anew.
    pub(crate) fn again(self, document: &mut Document) {
        for Seen { list, first, under } in self.0 {
            let Some(layout) = document.last_layout() else {
                return;
            };
            let (Some(within), Some(now)) = (layout.rect_of(list), layout.rect_of(first)) else {
                continue;
            };
            let moved = now.y - within.y - under;
            let most = document.max_scroll(list).1;
            if let Some((_, down)) = document.scroll.get_mut(&list) {
                *down = (*down + moved).clamp(0.0, most);
            }
        }
    }
}

/// The first thing seen in `list`, unless it is at its end, where it is
/// made to stay.
fn seen_in(document: &mut Document, list: NodeId, scale: f32) -> Option<Seen> {
    let Some(&(across, down)) = document.scroll.get(&list) else {
        document.scroll.insert(list, (0.0, f32::MAX));
        return None;
    };
    let layout = document.last_layout()?;
    let within = layout.rect_of(list)?;
    if (document.max_scroll(list).1 - down) * scale < AT_END {
        document.scroll.insert(list, (across, f32::MAX));
        return None;
    }
    let top = within.y + down;
    let (first, at) = first_seen(document, layout, list, (top, top + within.h))?;
    Some(Seen { list, first, under: at - within.y })
}

/// The first thing in `within` that is seen from its top on between `top`
/// and `foot`, and where that is; if there is none, the first one seen in
/// part. What is not on the page any more, and what is not in its flow,
/// holds nothing.
fn first_seen(
    document: &Document,
    layout: &Layout,
    within: NodeId,
    (top, foot): (f32, f32),
) -> Option<(NodeId, f32)> {
    let mut part = None;
    for child in document.children(within) {
        let Some(rect) = layout.rect_of(child) else {
            continue;
        };
        if rect.y + rect.h <= top || rect.y >= foot || !flows(document, child) {
            continue;
        }
        if rect.y >= top {
            return Some((child, rect.y));
        }
        let deeper = first_seen(document, layout, child, (top, foot));
        if deeper.is_some_and(|(_, at)| at >= top) {
            return deeper;
        }
        part = part.or(deeper).or(Some((child, rect.y)));
    }
    part
}

/// Whether `id` is moved by what is above it.
fn flows(document: &Document, id: NodeId) -> bool {
    let position = document.computed(id).map(|style| style.position);
    !matches!(position, Some(Position::Absolute | Position::Fixed))
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use super::*;
    use crate::{Images, draw, element_at};
    use render::{Canvas, Fonts, Rect};

    fn viewport() -> Viewport {
        Viewport::new(Rect::new(10.0, 20.0, 200.0, 300.0), false)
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

    /// A conversation 100 high of ten messages of 20, which begins at its
    /// end; and its number.
    fn conversation() -> (Document, NodeId) {
        let mut document = Document::new();
        let mut markup = "<div id='list' data-scroll='end'>".to_owned();
        for message in 0..10 {
            let _ = write!(markup, "<p id='m{message}'><b>{message}</b></p>");
        }
        document.set_markup(dom::ROOT, &(markup + "</div>")).unwrap().unwrap();
        let sheet = "body { margin: 0; } #list { height: 100px; overflow-y: auto; } \
                     p { min-height: 20px; margin: 0; } b { display: block; height: 20px; font-size: 10px; }";
        document.add_stylesheet(sheet).unwrap();
        show(&mut document);
        let list = document.element_by_id("list").unwrap();
        (document, list)
    }

    fn show(document: &mut Document) {
        let (canvas, fonts) = (&mut Canvas::new(240, 340), &mut Fonts::new());
        draw(document, viewport(), canvas, fonts, &Images::default());
    }

    /// Where a message is on the screen, from the page's top.
    fn seen_at(document: &Document, message: &str) -> f32 {
        let id = document.element_by_id(message).unwrap();
        crate::on_screen(document, id, viewport()).unwrap().y - 20.0
    }

    /// A message, 20 high, put before `before`, or after them all.
    fn say(document: &mut Document, list: NodeId, before: Option<&str>) {
        let message = document.create_element("p").unwrap();
        let before = before.and_then(|id| document.element_by_id(id));
        document.insert_before(list, message, before).unwrap();
        show(document);
    }

    fn scroll(document: &mut Document, by: f32) {
        assert!(scroll_at(document, viewport(), (50.0, 50.0), (0.0, by)));
        show(document);
    }

    #[test]
    fn a_list_a_finger_brought_back_to_its_end_stays_there_as_more_comes() {
        let (mut document, list) = conversation();
        assert_eq!(seen_at(&document, "m9"), 80.0);
        scroll(&mut document, -30.0);
        say(&mut document, list, None);
        assert_eq!(seen_at(&document, "m9"), 110.0, "scrolled away, it stays where it is");
        scroll(&mut document, 500.0);
        assert_eq!(seen_at(&document, "m9"), 60.0, "at its end again");
        say(&mut document, list, None);
        assert_eq!(seen_at(&document, "m9"), 40.0, "and with what comes");
    }

    #[test]
    fn a_list_asked_to_show_its_last_message_stays_at_its_end() {
        let (mut document, list) = conversation();
        scroll(&mut document, -60.0);
        let newest = document.element_by_id("m9").unwrap();
        document.set_attribute(newest, "data-scroll-top", "1").unwrap();
        show(&mut document);
        say(&mut document, list, None);
        assert_eq!(seen_at(&document, "m9"), 60.0);
    }

    #[test]
    fn a_finger_leaves_the_end_by_a_pixel() {
        let (mut document, list) = conversation();
        scroll(&mut document, -1.0);
        assert_eq!(document.scroll.get(&list), Some(&(0.0, 99.0)));
        show(&mut document);
        assert_eq!(document.scroll.get(&list), Some(&(0.0, 99.0)));
    }

    #[test]
    fn what_comes_or_grows_above_moves_nothing_that_is_seen() {
        let (mut document, list) = conversation();
        scroll(&mut document, -50.0);
        assert_eq!(seen_at(&document, "m3"), 10.0);
        say(&mut document, list, Some("m0"));
        assert_eq!(seen_at(&document, "m3"), 10.0, "an earlier message loaded");
        let above = document.element_by_id("m1").unwrap();
        document.set_attribute(above, "style", "height: 90px").unwrap();
        show(&mut document);
        assert_eq!(seen_at(&document, "m3"), 10.0, "a picture come");
        // At its very top too, where the first ones are loaded.
        scroll(&mut document, -500.0);
        let first = document.children(list)[0];
        say(&mut document, list, Some("m0"));
        assert_eq!(crate::on_screen(&document, first, viewport()).unwrap().y, 20.0);
    }

    #[test]
    fn a_message_seen_in_part_grows_out_of_sight() {
        let (mut document, _) = conversation();
        let half = document.element_by_id("m2").unwrap();
        let picture = document.create_element("i").unwrap();
        let words = document.children(half)[0];
        document.insert_before(half, picture, Some(words)).unwrap();
        document.set_attribute(picture, "style", "display: block; height: 10px").unwrap();
        show(&mut document);
        scroll(&mut document, -62.0);
        assert_eq!(seen_at(&document, "m2"), -8.0, "its picture is nearly out of sight");
        document.set_attribute(picture, "style", "display: block; height: 70px").unwrap();
        show(&mut document);
        assert_eq!(seen_at(&document, "m3"), 22.0, "what is seen from its top on is held");
    }

    #[test]
    fn what_is_seen_stays_when_the_first_of_it_goes() {
        let (mut document, _) = conversation();
        scroll(&mut document, -60.0);
        let gone = document.element_by_id("m2").unwrap();
        document.release(gone);
        show(&mut document);
        assert_eq!(seen_at(&document, "m3"), 20.0);
    }
}
