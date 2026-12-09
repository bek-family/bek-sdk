//! A finger moving on a page. Its first move decides what it does: put
//! down on a slider, it slides it; up or down, it scrolls what is under it;
//! sideways over an element that listens for swipes (a row to swipe away,
//! a photo to swipe to the next one), it moves that element with it, and
//! swipes it when lifted far enough along.

use bek_dom::{Document, NodeId};
use render::Fonts;

use crate::Viewport;

/// The part of its width an element is moved along to be swiped; less, and
/// it goes back.
const SWIPE_SHARE: f32 = 1.0 / 3.0;

/// What a finger moving on a page does.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Drag {
    /// Put down; not moved yet.
    #[default]
    Begun,
    Scrolling,
    /// Moving `element` sideways, by `moved` so far.
    Swiping {
        element: NodeId,
        moved: f32,
    },
    /// Sliding the slider `element`, last to `x` in the page's pixels.
    Sliding {
        element: NodeId,
        x: f32,
    },
}

impl Drag {
    /// The finger, now at `at` on the screen, moved by `by` since its last
    /// move (since it was put down, the first time): what is under it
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
            Drag::Begun | Drag::Scrolling => {
                crate::scroll_at(document, viewport, at, (-by.0, -by.1))
            }
            Drag::Sliding { element, x } => {
                *x = viewport.to_page(at.0, at.1).0;
                crate::slide::slide(document, *element, *x, false)
            }
            Drag::Swiping { element, moved } => {
                // In the page's pixels, as the element's width is.
                *moved += by.0 / viewport.factor();
                document.shift = Some((*element, *moved));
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
            Drag::Begun | Drag::Scrolling => return false,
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

/// What a finger's first move, by `by` to `at`, makes it do: swipe the
/// element it was put down on, or one around it, that listens for swipes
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
    if let Some(element) =
        under.filter(|&id| crate::slide::value_at(document, id, page_x).is_some())
    {
        return Drag::Sliding { element, x: page_x };
    }
    if by.0.abs() <= by.1.abs() {
        return Drag::Scrolling;
    }
    under
        .and_then(|under| listening(document, under, "swipe"))
        .map_or(Drag::Scrolling, |element| Drag::Swiping { element, moved: 0.0 })
}

/// `from`, or the nearest element around it, that listens for `kind`.
fn listening(document: &Document, from: NodeId, kind: &str) -> Option<NodeId> {
    let mut at = Some(from);
    while let Some(id) = at {
        let node = document.node(id)?;
        let listens = node.element().is_some_and(|e| e.listeners.iter().any(|k| k == kind));
        if listens {
            return Some(id);
        }
        at = node.parent;
    }
    None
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
    fn a_finger_moving_up_scrolls_and_one_on_a_row_not_listening_too() {
        let (mut document, _) = page();
        let (mut drag, fonts) = (Drag::default(), &mut Fonts::new());
        assert!(drag.moved(&mut document, viewport(), fonts, (100.0, 10.0), (5.0, -30.0)));
        assert_eq!(drag, Drag::Scrolling);
        drag.moved(&mut document, viewport(), fonts, (40.0, 10.0), (-60.0, 0.0));
        assert_eq!(document.shift, None, "it scrolls until it is lifted");
        assert!(!drag.released(&mut document));
        let mut drag = Drag::default();
        drag.moved(&mut document, viewport(), fonts, (40.0, 50.0), (-60.0, 0.0));
        assert_eq!(drag, Drag::Scrolling, "Two does not listen");
    }
}
