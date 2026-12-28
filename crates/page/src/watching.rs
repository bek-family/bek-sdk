//! What an app watches of what scrolls, told to it once as it begins to be
//! so and once as it ends, never at each frame:
//!
//! - `end`, of a list (`data-near-end`: within how many pixels): whether its
//!   end is that near what is seen, or seen. Told as it first shows, too.
//! - `sight`, of an element in one (`data-near-sight`): whether it is that
//!   near what is seen of all that scrolls it, or seen. What is hidden is
//!   not; what was never in sight is not told that it is out of it.

use bek_dom::layout::Rect;
use bek_dom::style::{Overflow, Position};
use bek_dom::{Document, NodeId};

use crate::{Viewport, dom};

/// Each element that watches told what is otherwise than it was told last,
/// by the page's last layout.
pub(crate) fn tell(document: &mut Document, viewport: Viewport) {
    for list in document.query_all(dom::ROOT, "[data-near-end]") {
        // Hidden, it is where it was left.
        if let Some(is) = is_near_end(document, list) {
            document.tell("end", list, is);
        }
    }
    let env = viewport.env();
    let page = Rect { x: 0.0, y: 0.0, w: env.width, h: env.height };
    for element in document.query_all(dom::ROOT, "[data-near-sight]") {
        let is = is_in_sight(document, element, page);
        if is || document.told("sight", element) == Some(true) {
            document.tell("sight", element, is);
        }
    }
}

/// How near is near for `id`, in the page's pixels, as its attribute `name`
/// says.
fn near(document: &Document, id: NodeId, name: &str) -> f32 {
    let said = document.get_attribute(id, name).and_then(|said| said.trim().parse::<f32>().ok());
    said.filter(|near| near.is_finite()).unwrap_or_default()
}

/// Whether the end of `list`, or of what scrolls it when it does not itself,
/// is near what is seen; none while it is hidden.
fn is_near_end(document: &Document, list: NodeId) -> Option<bool> {
    document.last_layout()?.rect_of(list)?;
    let mut scroller = list;
    while !scrolls(document, scroller) {
        scroller = document.parent(scroller)?;
    }
    let most = document.max_scroll(scroller).1;
    Some(most - scrolled(document, scroller).1 <= near(document, list, "data-near-end"))
}

/// Whether `id` is near what is seen of everything that scrolls it, and of
/// the page.
fn is_in_sight(document: &Document, id: NodeId, page: Rect) -> bool {
    let near = near(document, id, "data-near-sight");
    let rect_of = |id| document.last_layout().and_then(|layout| layout.rect_of(id));
    let Some(mut place) = rect_of(id) else {
        return false;
    };
    let mut at = id;
    while let Some(around) = document.parent(at).filter(|_| !is_fixed(document, at)) {
        if scrolls(document, around) {
            let (across, down) = scrolled(document, around);
            (place.x, place.y) = (place.x - across, place.y - down);
            if !rect_of(around).is_some_and(|seen| meets(&place, &seen, near)) {
                return false;
            }
        }
        at = around;
    }
    meets(&place, &page, near)
}

/// Whether `place` is within `near` of `seen`.
fn meets(place: &Rect, seen: &Rect, near: f32) -> bool {
    let along = |from: f32, size: f32, seen: f32, seen_size: f32| {
        from + size > seen - near && from < seen + seen_size + near
    };
    along(place.x, place.w, seen.x, seen.w) && along(place.y, place.h, seen.y, seen.h)
}

/// How far `id` is scrolled, no further than it can be.
fn scrolled(document: &Document, id: NodeId) -> (f32, f32) {
    let (across, down) = document.scroll.get(&id).copied().unwrap_or_default();
    let (most_across, most_down) = document.max_scroll(id);
    (across.clamp(0.0, most_across), down.clamp(0.0, most_down))
}

/// Whether what is in `id` scrolls, if there is more of it than it shows.
fn scrolls(document: &Document, id: NodeId) -> bool {
    let overflow = document.computed(id).map(|style| style.overflow);
    let scrolls = |way: Overflow| matches!(way, Overflow::Scroll | Overflow::Auto);
    id == dom::ROOT || overflow.is_some_and(|ways| ways.into_iter().any(scrolls))
}

fn is_fixed(document: &Document, id: NodeId) -> bool {
    document.computed(id).is_some_and(|style| style.position == Position::Fixed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Images, draw, scroll_at};
    use render::{Canvas, Fonts};

    /// A list 100 high of twenty rows of 20, whose third row and whose end
    /// are watched, both within 30 pixels.
    fn page() -> Document {
        let mut document = Document::new();
        let rows = "<p></p><p></p><p id='third' data-near-sight='30'></p>".to_owned();
        let rows = rows + &"<p></p>".repeat(17);
        let markup =
            format!("<div id='layer'><div id='list' data-near-end='30'>{rows}</div></div>");
        document.set_markup(dom::ROOT, &markup).unwrap().unwrap();
        let sheet = "body { margin: 0; } #list { height: 100px; overflow-y: auto; } \
                     p { height: 20px; margin: 0; } .away { display: none; }";
        document.add_stylesheet(sheet).unwrap();
        for (id, kind) in [("third", "sight"), ("list", "end")] {
            let id = document.element_by_id(id).unwrap();
            document.listen(id, kind).unwrap();
        }
        document
    }

    fn viewport() -> Viewport {
        Viewport::new(render::Rect::new(0.0, 0.0, 200.0, 300.0), false)
    }

    /// What the page is told as it shows, scrolled by `by`.
    fn told(document: &mut Document, by: f32) -> Vec<String> {
        scroll_at(document, viewport(), (50.0, 50.0), (0.0, by));
        let (canvas, fonts) = (&mut Canvas::new(200, 300), &mut Fonts::new());
        draw(document, viewport(), canvas, fonts, &Images::default());
        let events = document.take_events().into_iter();
        events.map(|event| format!("{} {}", event.kind, event.value)).collect()
    }

    #[test]
    fn a_list_says_when_its_end_comes_near_and_when_it_leaves() {
        let mut document = page();
        assert_eq!(told(&mut document, 0.0), ["end false", "sight true"], "as it first shows");
        assert_eq!(told(&mut document, 200.0), ["sight false"]);
        assert_eq!(told(&mut document, 69.0), [""; 0], "31 left of 300");
        assert_eq!(told(&mut document, 1.0), ["end true"]);
        assert_eq!(told(&mut document, 30.0), [""; 0], "at the very end nothing is new");
        assert_eq!(told(&mut document, -31.0), ["end false"]);
    }

    #[test]
    fn an_element_says_when_it_comes_near_what_is_seen_and_when_it_leaves() {
        let mut document = page();
        told(&mut document, 0.0);
        // It ends 60 down the list: 89 scrolled, it is 29 over what is seen.
        assert_eq!(told(&mut document, 89.0), [""; 0]);
        assert_eq!(told(&mut document, 1.0), ["sight false"]);
        assert_eq!(told(&mut document, -90.0), ["sight true"]);
    }

    #[test]
    fn what_is_hidden_is_out_of_sight_and_a_list_hidden_keeps_its_word() {
        let mut document = page();
        told(&mut document, 0.0);
        let layer = document.element_by_id("layer").unwrap();
        document.set_attribute(layer, "class", "away").unwrap();
        assert_eq!(told(&mut document, 0.0), ["sight false"]);
        document.set_attribute(layer, "class", "").unwrap();
        assert_eq!(told(&mut document, 0.0), ["sight true"]);
    }

    #[test]
    fn a_short_list_is_at_its_end() {
        let mut document = Document::new();
        let markup = "<div id='list' data-near-end='0'><p>One</p></div>";
        document.set_markup(dom::ROOT, markup).unwrap().unwrap();
        let list = document.element_by_id("list").unwrap();
        document.listen(list, "end").unwrap();
        assert_eq!(told(&mut document, 0.0), ["end true"]);
    }
}
