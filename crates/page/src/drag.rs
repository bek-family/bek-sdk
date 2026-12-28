//! A finger moving on a page. Its first move decides what it does: put
//! down on a slider, it slides it; up or down, it scrolls what is under it
//! up or down, and sideways, sideways — that way only, whatever way the
//! finger goes after, as a phone's pages scroll;
//! sideways over an element that listens for swipes (a row to swipe away,
//! a photo to swipe to the next one), it moves that element with it, and
//! swipes it when lifted far enough along; to the left over one that listens
//! for that alone (`swipe-left`: a message to answer), it moves it a little
//! way (`data-swipe-most`), and no further. Over one that listens for where
//! a finger is along it (`point`: a list's letters at its edge), any way it
//! goes it says so, from its top to its foot, and `up` once it is lifted.

use bek_dom::{Document, NodeId};
use render::Fonts;

use crate::Viewport;

/// The part of its width an element is moved along to be swiped; less, and
/// it goes back.
const SWIPE_SHARE: f32 = 1.0 / 3.0;
/// How far an element is moved to the left at most, and how far to be
/// swiped so, in the page's pixels, if it says nothing (`data-swipe-most`).
const LEFT_MOST: f32 = 72.0;
const LEFT_ENOUGH: f32 = 56.0;

/// The way a finger scrolls what it was put down on, from its first move
/// until it is lifted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Sideways,
    UpAndDown,
}

impl Way {
    /// What of a move by `by` is this way.
    #[must_use]
    pub fn of(self, by: (f32, f32)) -> (f32, f32) {
        match self {
            Way::Sideways => (by.0, 0.0),
            Way::UpAndDown => (0.0, by.1),
        }
    }
}

/// What a finger moving on a page does.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Drag {
    /// Put down; not moved yet.
    #[default]
    Begun,
    /// Scrolling what is under `at`, where it was put down, one way.
    Scrolling { at: (f32, f32), way: Way },
    /// Moving `element` sideways, by `moved` so far.
    Swiping { element: NodeId, moved: f32 },
    /// Moving `element` to the left, by `most` at most, the finger gone
    /// `moved` so far.
    Pulling { element: NodeId, moved: f32, most: f32 },
    /// Sliding the slider `element`, last to `x` in the page's pixels.
    Sliding { element: NodeId, x: f32 },
    /// Telling `element` where along it the finger is.
    Pointing { element: NodeId },
}

impl Drag {
    /// The finger, now at `at` on the screen, moved by `by` since its last
    /// move (since it was put down, the first time, all the way it went
    /// until it was a drag, which says the way it goes): what is under it
    /// scrolled, or the element it swipes moved with it. Whether the page
    /// changed.
    pub fn moved(
        &mut self,
        document: &mut Document,
        viewport: Viewport,
        fonts: &mut Fonts,
        at: (f32, f32),
        by: (f32, f32),
    ) -> bool {
        if *self == Drag::Begun {
            *self = begun(document, viewport, fonts, at, by);
        }
        match self {
            Drag::Begun => false,
            Drag::Scrolling { at, way } => {
                let (dx, dy) = way.of(by);
                crate::scroll_at(document, viewport, *at, (-dx, -dy))
            }
            Drag::Sliding { element, x } => {
                *x = viewport.to_page(at.0, at.1).0;
                crate::slide::slide(document, *element, *x, false)
            }
            Drag::Pointing { element } => {
                let Some(rect) = crate::on_screen(document, *element, viewport) else {
                    return false;
                };
                let share = |from: f32, size: f32| (from / size.max(1.0)).clamp(0.0, 1.0);
                let down = share(at.1 - rect.y, rect.height);
                let across = share(at.0 - rect.x, rect.width);
                // And where on it, in the page's pixels, past its edges too:
                // what is dragged both ways.
                let scale = viewport.factor();
                let (x, y) = ((at.0 - rect.x) / scale, (at.1 - rect.y) / scale);
                document.dispatch("point", *element, &format!("{down:.4} {across:.4}"), x, y);
                true
            }
            Drag::Swiping { element, moved } => {
                // In the page's pixels, as the element's width is.
                *moved += by.0 / viewport.factor();
                document.shift = Some((*element, *moved));
                true
            }
            Drag::Pulling { element, moved, most } => {
                *moved += by.0 / viewport.factor();
                document.shift = Some((*element, moved.clamp(-*most, 0.0)));
                true
            }
        }
    }

    /// The finger lifted: the element it moved swiped, the way it went, if
    /// it went far enough; put back where it was either way. Whether the
    /// page changed.
    pub fn released(&mut self, document: &mut Document) -> bool {
        let (element, moved) = match std::mem::take(self) {
            Drag::Swiping { element, moved } => (element, moved),
            Drag::Sliding { element, x } => return crate::slide::slide(document, element, x, true),
            Drag::Pointing { element } => {
                document.dispatch("point", element, "up", 0.0, 0.0);
                return true;
            }
            Drag::Pulling { element, moved, most } => {
                document.shift = None;
                if -moved >= LEFT_ENOUGH.min(most) {
                    document.dispatch("swipe-left", element, "", 0.0, 0.0);
                }
                return true;
            }
            Drag::Begun | Drag::Scrolling { .. } => return false,
        };
        document.shift = None;
        let width = document.last_layout().and_then(|layout| layout.rect_of(element));
        let far = width.is_some_and(|rect| moved.abs() >= rect.w * SWIPE_SHARE);
        if far && moved != 0.0 {
            let way = if moved < 0.0 { "left" } else { "right" };
            document.dispatch("swipe", element, way, 0.0, 0.0);
        }
        true
    }
}

/// What a finger's first move, by `by` to `at`, makes it do: tell the
/// element it was put down on, or one around it, that listens for it where
/// the finger is along it; swipe one that listens for swipes, that way,
/// when it went more sideways than up or down; else scroll.
fn begun(
    document: &mut Document,
    viewport: Viewport,
    fonts: &mut Fonts,
    at: (f32, f32),
    by: (f32, f32),
) -> Drag {
    let from = (at.0 - by.0, at.1 - by.1);
    let under = crate::element_at(document, viewport, fonts, from);
    let page_x = viewport.to_page(from.0, from.1).0;
    if let Some(element) = under.and_then(|under| listening(document, under, "point")) {
        return Drag::Pointing { element };
    }
    if let Some(element) =
        under.filter(|&id| crate::slide::value_at(document, id, page_x).is_some())
    {
        return Drag::Sliding { element, x: page_x };
    }
    if by.0.abs() <= by.1.abs() {
        return Drag::Scrolling { at: from, way: Way::UpAndDown };
    }
    let mut at = under;
    while let Some(element) = at {
        if listens(document, element, "swipe") {
            return Drag::Swiping { element, moved: 0.0 };
        }
        if by.0 < 0.0 && listens(document, element, "swipe-left") {
            return Drag::Pulling { element, moved: 0.0, most: left_most(document, element) };
        }
        at = document.parent(element);
    }
    Drag::Scrolling { at: from, way: Way::Sideways }
}

/// How far `element` says it is moved to the left at most.
fn left_most(document: &Document, element: NodeId) -> f32 {
    let said = document.get_attribute(element, "data-swipe-most");
    let said = said.and_then(|said| said.trim().parse::<f32>().ok());
    said.filter(|most| *most > 0.0).unwrap_or(LEFT_MOST)
}

/// `from`, or the nearest element around it, that listens for `kind`.
pub(crate) fn listening(document: &Document, from: NodeId, kind: &str) -> Option<NodeId> {
    let mut at = Some(from);
    while let Some(id) = at {
        if listens(document, id, kind) {
            return Some(id);
        }
        at = document.parent(id);
    }
    None
}

/// Whether `id` itself listens for `kind`.
pub(crate) fn listens(document: &Document, id: NodeId, kind: &str) -> bool {
    let element = document.node(id).and_then(crate::dom::Node::element);
    element.is_some_and(|element| element.listeners.iter().any(|listened| listened == kind))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{dom, draw};
    use render::{Canvas, Rect};

    /// A page of two rows 200 pixels wide, the first listening for swipes,
    /// in a list that scrolls; and the first row's id.
    fn page() -> (Document, NodeId) {
        let mut document = Document::new();
        let rows = "<div id='list'><p id='one'><b>One</b></p><p>Two</p><p>Three</p></div>";
        document.set_markup(dom::ROOT, rows).unwrap().unwrap();
        let sheet = "body { margin: 0; } #list { height: 60px; overflow-y: auto; } \
                     p { height: 40px; margin: 0; }";
        document.add_stylesheet(sheet).unwrap();
        let one = document.element_by_id("one").unwrap();
        document.listen(one, "swipe").unwrap();
        let viewport = viewport();
        draw(&mut document, viewport, &mut Canvas::new(200, 100), &mut Fonts::new(), &images());
        (document, one)
    }

    fn viewport() -> Viewport {
        Viewport::new(Rect::new(0.0, 0.0, 200.0, 100.0), false)
    }

    fn images() -> crate::Images {
        crate::Images::default()
    }

    #[test]
    fn a_row_moved_far_sideways_is_swiped_that_way() {
        let (mut document, one) = page();
        let (mut drag, fonts) = (Drag::default(), &mut Fonts::new());
        assert!(drag.moved(&mut document, viewport(), fonts, (100.0, 22.0), (-20.0, 2.0)));
        drag.moved(&mut document, viewport(), fonts, (50.0, 22.0), (-50.0, 0.0));
        assert_eq!(document.shift, Some((one, -70.0)), "the row follows the finger");
        assert!(drag.released(&mut document));
        assert_eq!(document.shift, None);
        let events = document.take_events();
        assert_eq!(events.len(), 1);
        assert_eq!((events[0].kind.as_str(), events[0].value.as_str()), ("swipe", "left"));
        assert_eq!(drag, Drag::Begun);
    }

    #[test]
    fn a_row_moved_a_little_goes_back_unswiped() {
        let (mut document, _) = page();
        let (mut drag, fonts) = (Drag::default(), &mut Fonts::new());
        drag.moved(&mut document, viewport(), fonts, (140.0, 20.0), (40.0, 0.0));
        assert!(drag.released(&mut document));
        assert_eq!(document.shift, None);
        assert_eq!(document.take_events().len(), 0, "no swipe");
    }

    #[test]
    fn a_message_is_moved_to_the_left_a_little_way_and_swiped_when_far_enough() {
        let (mut document, one) = page();
        document.unlisten(one, "swipe").unwrap();
        document.listen(one, "swipe-left").unwrap();
        document.set_attribute(one, "data-swipe-most", "72").unwrap();
        let (mut drag, fonts) = (Drag::default(), &mut Fonts::new());
        drag.moved(&mut document, viewport(), fonts, (130.0, 22.0), (-20.0, 2.0));
        assert_eq!(document.shift, Some((one, -20.0)));
        drag.moved(&mut document, viewport(), fonts, (30.0, 22.0), (-100.0, 0.0));
        assert_eq!(document.shift, Some((one, -72.0)), "no further, wherever the finger goes");
        // Back until it is not far enough any more, and past where it began.
        for (by, shown) in [(65.0, -55.0), (80.0, 0.0), (-80.0, -55.0)] {
            drag.moved(&mut document, viewport(), fonts, (90.0, 22.0), (by, 0.0));
            assert_eq!(document.shift, Some((one, shown)));
        }
        assert!(drag.released(&mut document));
        assert_eq!((document.shift, document.take_events().len()), (None, 0));
        drag.moved(&mut document, viewport(), fonts, (90.0, 22.0), (-56.0, 0.0));
        assert!(drag.released(&mut document));
        let events = document.take_events();
        assert_eq!((events.len(), events[0].kind.as_str()), (1, "swipe-left"));
        // To the right it is not moved.
        drag.moved(&mut document, viewport(), fonts, (90.0, 22.0), (40.0, 0.0));
        assert!(matches!(drag, Drag::Scrolling { way: Way::Sideways, .. }));
        assert_eq!(document.shift, None);
    }

    /// A slider from 8 to 64, 200 pixels wide, at 20; and its id.
    fn slider() -> (Document, NodeId) {
        let mut document = Document::new();
        let markup = "<input id='s' type='range' min='8' max='64' value='20'>";
        document.set_markup(dom::ROOT, markup).unwrap().unwrap();
        let sheet = "body { margin: 0; } input { display: block; width: 200px; height: 20px; }";
        document.add_stylesheet(sheet).unwrap();
        let slider = document.element_by_id("s").unwrap();
        document.listen(slider, "change").unwrap();
        draw(&mut document, viewport(), &mut Canvas::new(200, 100), &mut Fonts::new(), &images());
        (document, slider)
    }

    #[test]
    fn a_slider_follows_the_finger_and_says_so_when_let_go() {
        let (mut document, slider) = slider();
        let (mut drag, fonts) = (Drag::default(), &mut Fonts::new());
        assert!(drag.moved(&mut document, viewport(), fonts, (60.0, 12.0), (5.0, 3.0)));
        assert!(matches!(drag, Drag::Sliding { .. }), "even moving more up than sideways");
        drag.moved(&mut document, viewport(), fonts, (150.0, 10.0), (90.0, -2.0));
        assert_eq!(document.value(slider), "50", "three quarters of 8 to 64");
        assert_eq!(document.take_events().len(), 0, "only change is listened to, once let go");
        assert!(drag.released(&mut document));
        let events = document.take_events();
        assert_eq!((events[0].kind.as_str(), events[0].value.as_str()), ("change", "50"));
        assert!(crate::tap(&mut document, viewport(), fonts, (0.0, 10.0)));
        assert_eq!(document.value(slider), "8", "a tap sets it too");
    }

    #[test]
    fn a_strip_is_told_where_along_it_the_finger_goes_and_when_it_is_lifted() {
        let mut document = Document::new();
        let rows = "<p>One</p><p>Two</p><p>Three</p><p>Four</p><p>Five</p>";
        let markup = format!("{rows}<div id='strip'><b>A</b></div>");
        document.set_markup(dom::ROOT, &markup).unwrap().unwrap();
        let sheet = "body { margin: 0; } p { height: 40px; margin: 0; } \
                     #strip { position: fixed; right: 0; top: 0; width: 20px; height: 100px; }";
        document.add_stylesheet(sheet).unwrap();
        let strip = document.element_by_id("strip").unwrap();
        document.listen(strip, "point").unwrap();
        let (canvas, fonts) = (&mut Canvas::new(200, 100), &mut Fonts::new());
        draw(&mut document, viewport(), canvas, fonts, &images());
        // The page scrolled under it: the strip stays where it is.
        crate::scroll_at(&mut document, viewport(), (50.0, 50.0), (0.0, 60.0));
        draw(&mut document, viewport(), canvas, fonts, &images());
        let mut drag = Drag::default();
        // Put down on its letter, and moved down as a scroll would be.
        assert!(drag.moved(&mut document, viewport(), fonts, (190.0, 30.0), (0.0, 20.0)));
        drag.moved(&mut document, viewport(), fonts, (190.0, 80.0), (0.0, 50.0));
        assert!(drag.released(&mut document));
        let events = document.take_events();
        let said: Vec<&str> = events.iter().map(|event| event.value.as_str()).collect();
        assert_eq!(said, ["0.3000 0.5000", "0.8000 0.5000", "up"]);
        assert!(events.iter().all(|event| event.kind == "point"));
        assert_eq!(
            document.scroll.get(&dom::ROOT),
            Some(&(0.0, 60.0)),
            "the page not scrolled by it"
        );
    }

    #[test]
    fn a_finger_moving_up_scrolls_and_one_on_a_row_not_listening_too() {
        let (mut document, _) = page();
        let (mut drag, fonts) = (Drag::default(), &mut Fonts::new());
        assert!(drag.moved(&mut document, viewport(), fonts, (100.0, 10.0), (5.0, -30.0)));
        assert!(matches!(drag, Drag::Scrolling { way: Way::UpAndDown, .. }));
        drag.moved(&mut document, viewport(), fonts, (40.0, 10.0), (-60.0, 0.0));
        assert_eq!(document.shift, None, "it scrolls until it is lifted");
        assert!(!drag.released(&mut document));
        let mut drag = Drag::default();
        drag.moved(&mut document, viewport(), fonts, (40.0, 50.0), (-60.0, 0.0));
        assert!(matches!(drag, Drag::Scrolling { way: Way::Sideways, .. }), "Two does not listen");
    }

    /// A page that scrolls up and down, a strip on it that scrolls
    /// sideways and whose content is higher than it; the page's and the
    /// strip's ids.
    fn shelves() -> (Document, NodeId, NodeId) {
        let mut document = Document::new();
        let markup = "<div id='page'><div id='strip'><p></p><p></p></div><i></i></div>";
        document.set_markup(dom::ROOT, markup).unwrap().unwrap();
        let sheet = "body { margin: 0; } #page { height: 100px; overflow-y: auto; } \
                     #strip { display: flex; height: 50px; overflow-x: auto; } \
                     p { width: 300px; height: 90px; margin: 0; flex-shrink: 0; } \
                     i { display: block; height: 400px; }";
        document.add_stylesheet(sheet).unwrap();
        let [page, strip] = ["page", "strip"].map(|id| document.element_by_id(id).unwrap());
        draw(&mut document, viewport(), &mut Canvas::new(200, 100), &mut Fonts::new(), &images());
        (document, page, strip)
    }

    #[test]
    fn a_finger_scrolls_one_way_until_it_is_lifted() {
        let (mut document, page, strip) = shelves();
        let fonts = &mut Fonts::new();
        let mut drag = Drag::default();
        // Up, from the strip: the page goes, however the finger strays.
        for by in [(3.0, -12.0), (-20.0, -10.0), (-25.0, 2.0)] {
            drag.moved(&mut document, viewport(), fonts, (100.0, 25.0), by);
        }
        assert_eq!(document.scroll.get(&page), Some(&(0.0, 20.0)));
        assert_eq!(document.scroll.get(&strip), None, "neither way");
        drag.released(&mut document);
        // Sideways on the strip: the strip goes, also once the finger is
        // off it.
        document.scroll.clear();
        let mut at = (150.0, 25.0);
        for by in [(-12.0, 4.0), (-30.0, 40.0), (-30.0, 25.0)] {
            at = (at.0 + by.0, at.1 + by.1);
            drag.moved(&mut document, viewport(), fonts, at, by);
        }
        assert_eq!(document.scroll.get(&strip), Some(&(72.0, 0.0)));
        assert_eq!(document.scroll.get(&page), None);
    }
}
