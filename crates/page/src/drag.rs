//! A finger moving on a page. Its first move decides what it does: put
//! down on a slider, it slides it; up or down, it scrolls what is under it
//! up or down, and sideways, sideways — that way only, whatever way the
//! finger goes after, as a phone's pages scroll;
//! sideways over an element that listens for swipes (a row to swipe away,
//! a photo to swipe to the next one), it moves that element with it, and
//! swipes it when lifted far enough along, or, where the page moves by
//! itself, lets it go on (`glide`); to the left over one that listens
//! for that alone (`swipe-left`: a message to answer), it moves it a little
//! way (`data-swipe-most`), and no further; to the right over a page that
//! goes back so (`turn`), and nothing on it that scrolls sideways, it turns
//! it back to the one it was opened on ([`crate::turn`]). Over one that
//! listens for where a finger is along it (`point`: a list's letters at its
//! edge), any way it goes it says so, from its top to its foot, and `up`
//! once it is lifted. Down over what is at its top, in one that listens for
//! that (`pull`: a sheet drawn down to be shut), it says how far.
//! One that listens for the finger itself (`finger`: a microphone held to
//! speak) has it from the moment it is put down ([`Drag::put`]), moved or
//! not. Two fingers are told, as they come apart or together, to what
//! listens for that (`pinch`: a photo seen from nearer).

use std::time::Instant;

use bek_dom::{Document, NodeId};
use render::{Fonts, Rect};

use crate::Viewport;
use crate::glide::{Glide, Swiped};
use crate::turn::Finger;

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
    /// Moving an element sideways.
    Swiping(Swiped),
    /// No finger any more: that element on its way, on or back.
    Gliding(Glide),
    /// Moving `element` to the left, by `most` at most, the finger gone
    /// `moved` so far.
    Pulling { element: NodeId, moved: f32, most: f32 },
    /// Telling `element`, at its top, how far `down` the finger has drawn it.
    Drawing { element: NodeId, down: f32 },
    /// Turning a page back to the one it was opened on.
    Turning(Finger),
    /// Sliding the slider `element`, last to `x` in the page's pixels.
    Sliding { element: NodeId, x: f32 },
    /// Telling `element` where along it the finger is.
    Pointing { element: NodeId },
    /// Telling the same to `element`, which has the finger from where it was
    /// put down until it is lifted, moved or not; of its `place` on the
    /// screen as it was then, wherever it goes meanwhile.
    Touching { element: NodeId, place: Rect },
    /// Telling `element` how far two fingers have come apart, which were
    /// `apart` of the screen's pixels from each other as they were put down,
    /// and how far the line between them has `turned` since, which is now
    /// that `way`; in degrees.
    Pinching { element: NodeId, apart: f32, way: f32, turned: f32 },
}

impl Drag {
    /// A finger put down at `at` on the screen: what listens for a finger
    /// there (`finger`) has it from now, and is told where on it it is.
    /// Whether something does: it is then no tap and no hold, and every move
    /// of it is to be given to `moved`, however small. Else it is nothing
    /// until it is a drag.
    pub fn put(
        &mut self,
        document: &mut Document,
        viewport: Viewport,
        fonts: &mut Fonts,
        at: (f32, f32),
    ) -> bool {
        self.taken(document);
        let under = crate::element_at(document, viewport, fonts, at);
        let Some(element) = under.and_then(|under| taking(document, under)) else {
            return false;
        };
        let Some(place) = crate::on_screen(document, element, viewport) else {
            return false;
        };
        *self = Drag::Touching { element, place };
        tell_place(document, ("finger", element), (place, viewport.factor()), at)
    }

    /// Two fingers at `fingers` on the screen: the element under the middle
    /// between them, or one around it, that listens for them (`pinch`) told
    /// how many times farther apart they are than as they were put down, how
    /// many degrees the line between them has turned since, clockwise, and
    /// where on it that middle is. Whether one does; what the first finger
    /// did until then ends so.
    pub fn pinched(
        &mut self,
        document: &mut Document,
        viewport: Viewport,
        fonts: &mut Fonts,
        fingers: [(f32, f32); 2],
    ) -> bool {
        let [one, other] = fingers;
        let (across, down) = (other.0 - one.0, other.1 - one.1);
        let (now, points) = (across.hypot(down).max(1.0), down.atan2(across).to_degrees());
        let middle = (f32::midpoint(one.0, other.0), f32::midpoint(one.1, other.1));
        if !matches!(self, Drag::Pinching { .. }) {
            // One that has a finger already is the only one two are for.
            let under = match *self {
                Drag::Touching { element, .. } => Some(element),
                _ => crate::element_at(document, viewport, fonts, middle),
            };
            let Some(element) = under.and_then(|under| listening(document, under, "pinch")) else {
                return false;
            };
            self.taken(document);
            *self = Drag::Pinching { element, apart: now, way: points, turned: 0.0 };
        }
        let Drag::Pinching { element, apart, way, turned } = self else {
            return false;
        };
        // Which of them is told first may change: the line is the same.
        let by = (points - *way + 90.0).rem_euclid(180.0) - 90.0;
        (*way, *turned) = (points, *turned + by);
        if let Some(place) = crate::on_screen(document, *element, viewport) {
            let (x, y) = place_on((place, viewport.factor()), middle).1;
            let said = format!("{:.4} {:.2}", now / *apart, *turned);
            document.dispatch("pinch", *element, &said, x, y);
        }
        true
    }

    /// The way it scrolls what is under it, if it does.
    #[must_use]
    pub fn way(&self) -> Option<Way> {
        match self {
            Drag::Scrolling { way, .. } => Some(*way),
            _ => None,
        }
    }

    /// Whether an element of the page has the finger, or both: it is to be
    /// told of all they do.
    #[must_use]
    pub fn has_finger(&self) -> bool {
        matches!(self, Drag::Touching { .. } | Drag::Pinching { .. })
    }

    /// The finger taken away for something else: what it moved put back, and
    /// what was told where it is told that it is no more. Whether the page
    /// changed.
    pub fn taken(&mut self, document: &mut Document) -> bool {
        match std::mem::take(self) {
            Drag::Begun | Drag::Scrolling { .. } | Drag::Sliding { .. } => false,
            Drag::Swiping(_) | Drag::Pulling { .. } => {
                document.shift = None;
                true
            }
            Drag::Gliding(glide) => {
                glide.end(document);
                true
            }
            Drag::Turning(finger) => finger.lifted(document, true, Instant::now()),
            Drag::Drawing { element, .. } => tell_lifted(document, "pull", element),
            Drag::Pointing { element } => tell_lifted(document, "point", element),
            Drag::Touching { element, .. } => tell_lifted(document, "finger", element),
            Drag::Pinching { element, .. } => tell_lifted(document, "pinch", element),
        }
    }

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
        self.moved_at(document, viewport, fonts, (at, by), Instant::now())
    }

    /// The same, at `now`.
    fn moved_at(
        &mut self,
        document: &mut Document,
        viewport: Viewport,
        fonts: &mut Fonts,
        (at, by): ((f32, f32), (f32, f32)),
        now: Instant,
    ) -> bool {
        let focused = document.focused;
        if *self == Drag::Begun {
            *self = begun(document, viewport, fonts, at, by);
        }
        let blurred = document.focused != focused;
        match self {
            // Two fingers are told of together (`pinched`), and what was let
            // go goes by itself (`glide`).
            Drag::Begun | Drag::Pinching { .. } | Drag::Gliding(_) => false,
            Drag::Scrolling { at, way } => {
                let (dx, dy) = way.of(by);
                crate::scroll_at(document, viewport, *at, (-dx, -dy)) || blurred
            }
            Drag::Sliding { element, x } => {
                *x = viewport.to_page(at.0, at.1).0;
                crate::slide::slide(document, *element, *x, false)
            }
            Drag::Pointing { element } => crate::on_screen(document, *element, viewport)
                .is_some_and(|place| {
                    tell_place(document, ("point", *element), (place, viewport.factor()), at)
                }),
            Drag::Touching { element, place } => {
                tell_place(document, ("finger", *element), (*place, viewport.factor()), at)
            }
            Drag::Swiping(swiped) => {
                // In the page's pixels, as the element's width is.
                swiped.moved(document, by.0 / viewport.factor(), now);
                true
            }
            Drag::Pulling { element, moved, most } => {
                *moved += by.0 / viewport.factor();
                document.shift = Some((*element, moved.clamp(-*most, 0.0)));
                true
            }
            Drag::Drawing { element, down } => {
                tell_drawn(document, (*element, down), by.1 / viewport.factor())
            }
            Drag::Turning(finger) => {
                let by = (by.0 / viewport.factor(), by.1 / viewport.factor());
                finger.moved(document, by, now)
            }
        }
    }

    /// The finger lifted: the element it moved swiped, the way it went, if
    /// it went far enough; put back where it was either way. Whether the
    /// page changed.
    pub fn released(&mut self, document: &mut Document) -> bool {
        match std::mem::take(self) {
            Drag::Swiping(swiped) => swiped.dropped(document),
            Drag::Gliding(glide) => glide.end(document),
            Drag::Sliding { element, x } => return crate::slide::slide(document, element, x, true),
            Drag::Pointing { element } => return tell_lifted(document, "point", element),
            Drag::Touching { element, .. } => return tell_lifted(document, "finger", element),
            Drag::Pinching { element, .. } => return tell_lifted(document, "pinch", element),
            Drag::Pulling { element, moved, most } => {
                document.shift = None;
                if -moved >= LEFT_ENOUGH.min(most) {
                    document.dispatch("swipe-left", element, "", 0.0, 0.0);
                }
            }
            Drag::Turning(finger) => return finger.lifted(document, false, Instant::now()),
            Drag::Drawing { element, .. } => return tell_lifted(document, "pull", element),
            Drag::Begun | Drag::Scrolling { .. } => return false,
        }
        true
    }

    /// The same, where the page is drawn as it moves by itself, each
    /// movement taking `pace` times as long as it does: what was moved
    /// sideways then goes on from where it is, by [`Drag::glide`]; none
    /// where nothing moves by itself.
    pub fn let_go(&mut self, document: &mut Document, now: Instant, pace: Option<f32>) -> bool {
        let (Drag::Swiping(swiped), Some(pace)) = (*self, pace) else {
            return self.released(document);
        };
        *self = swiped.let_go(document, now, pace).map_or(Drag::Begun, Drag::Gliding);
        true
    }

    /// What was let go moved on to where it is at `now`; whether the page
    /// changed.
    pub fn glide(&mut self, document: &mut Document, now: Instant) -> bool {
        let Drag::Gliding(glide) = self else {
            return false;
        };
        if !glide.step(document, now) {
            *self = Drag::Begun;
        }
        true
    }

    /// Whether what was let go is on its way: no finger is on the page then.
    #[must_use]
    pub fn is_gliding(&self) -> bool {
        matches!(self, Drag::Gliding(_))
    }
}

/// Where on an element at `place`, drawn at `scale`, the place `at` of the
/// screen is: as shares of it, down and across, never past its edges; and
/// across and down in the page's pixels, past them too, as what is dragged
/// both ways is.
fn place_on((place, scale): (Rect, f32), at: (f32, f32)) -> ((f32, f32), (f32, f32)) {
    let share = |from: f32, size: f32| (from / size.max(1.0)).clamp(0.0, 1.0);
    let shares = (share(at.1 - place.y, place.height), share(at.0 - place.x, place.width));
    (shares, ((at.0 - place.x) / scale, (at.1 - place.y) / scale))
}

/// The element told, by an event of that kind, where on it the finger is,
/// it being at a place drawn at a scale.
fn tell_place(
    document: &mut Document,
    (kind, element): (&str, NodeId),
    drawn: (Rect, f32),
    at: (f32, f32),
) -> bool {
    let ((down, across), (x, y)) = place_on(drawn, at);
    document.dispatch(kind, element, &format!("{down:.4} {across:.4}"), x, y);
    true
}

/// The element told how far `down` it is drawn (`pull`), which is `more`
/// than it was.
fn tell_drawn(document: &mut Document, (element, down): (NodeId, &mut f32), more: f32) -> bool {
    *down += more;
    document.dispatch("pull", element, &format!("{:.1}", down.max(0.0)), 0.0, 0.0);
    true
}

/// The element told that the finger, or the two, are there no more.
fn tell_lifted(document: &mut Document, kind: &str, element: NodeId) -> bool {
    document.dispatch(kind, element, "up", 0.0, 0.0);
    true
}

/// What has a finger put down on `under`: it, or the nearest around it, that
/// listens for that; none when what takes its tap, its hold or its text is
/// nearer.
fn taking(document: &Document, under: NodeId) -> Option<NodeId> {
    let mut at = Some(under);
    while let Some(id) = at {
        if listens(document, id, "finger") {
            return Some(id);
        }
        let control = document.node(id).and_then(crate::dom::Node::element);
        let control = control.is_some_and(|it| it.is_field() || it.is_select() || it.is_toggle());
        if control || ["click", "hold", "point"].iter().any(|kind| listens(document, id, kind)) {
            return None;
        }
        at = document.parent(id);
    }
    None
}

/// What a finger's first move, by `by` to `at`, makes it do: tell the
/// element it was put down on, or one around it, that listens for it where
/// the finger is along it; swipe one that listens for swipes, that way,
/// when it went more sideways than up or down, or turn back the page; draw
/// down one that listens for that and is at its top; else scroll.
fn begun(
    document: &mut Document,
    viewport: Viewport,
    fonts: &mut Fonts,
    at: (f32, f32),
    by: (f32, f32),
) -> Drag {
    let from = (at.0 - by.0, at.1 - by.1);
    // The finger before was never said to be lifted.
    if let Some(turn) = &mut document.turn {
        turn.lifted.get_or_insert(false);
    }
    let under = crate::element_at(document, viewport, fonts, from);
    let page_x = viewport.to_page(from.0, from.1).0;
    // One its host did not say was put down.
    if let Some(element) = under.and_then(|under| taking(document, under))
        && let Some(place) = crate::on_screen(document, element, viewport)
    {
        return Drag::Touching { element, place };
    }
    if let Some(element) = under.and_then(|under| listening(document, under, "point")) {
        return Drag::Pointing { element };
    }
    if let Some(element) =
        under.filter(|&id| crate::slide::value_at(document, id, page_x).is_some())
    {
        return Drag::Sliding { element, x: page_x };
    }
    if by.0.abs() <= by.1.abs() {
        return up_or_down(document, (under, from), by.1);
    }
    let (mut at, mut scrolls) = (under, false);
    while let Some(element) = at {
        if listens(document, element, "swipe") {
            return Drag::Swiping(Swiped::on(element));
        }
        scrolls |= document.max_scroll(element).0 > 0.0;
        let turns = by.0 > 0.0 && !scrolls && listens(document, element, "turn");
        // One page at a time.
        if turns && document.turn.is_none() {
            return Drag::Turning(Finger::on(element));
        }
        if by.0 < 0.0 && listens(document, element, "swipe-left") {
            return Drag::Pulling { element, moved: 0.0, most: left_most(document, element) };
        }
        at = document.parent(element);
    }
    Drag::Scrolling { at: from, way: Way::Sideways }
}

/// What a finger put down on `under`, at `from`, does as it goes `down`, or
/// up.
fn up_or_down(
    document: &mut Document,
    (under, from): (Option<NodeId>, (f32, f32)),
    down: f32,
) -> Drag {
    crate::scrolling::blur(document, under);
    let element = under.filter(|_| down > 0.0).and_then(|under| drawn(document, under));
    let scrolls = Drag::Scrolling { at: from, way: Way::UpAndDown };
    element.map_or(scrolls, |element| Drag::Drawing { element, down: 0.0 })
}

/// What a finger put down on `from` draws down (`pull`): it, or the nearest
/// around it that listens for that; none while that, or what is in it there,
/// is scrolled away from its top.
fn drawn(document: &Document, from: NodeId) -> Option<NodeId> {
    let mut at = Some(from);
    while let Some(id) = at {
        if document.scroll.get(&id).is_some_and(|(_, down)| *down > 0.0) {
            return None;
        }
        if listens(document, id, "pull") {
            return Some(id);
        }
        at = document.parent(id);
    }
    None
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
    use render::Canvas;
    use std::time::Duration;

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

    /// The first row moved by each of `moves`, a hundredth of a second after
    /// one another, and let go: where it is after each 40 ms from then, until
    /// it is there, and what was told.
    fn let_go(document: &mut Document, moves: &[f32]) -> (Vec<Option<f32>>, Vec<String>) {
        let (mut drag, fonts, mut now) = (Drag::default(), &mut Fonts::new(), Instant::now());
        for by in moves {
            drag.moved_at(document, viewport(), fonts, ((100.0, 22.0), (*by, 0.0)), now);
            now += Duration::from_millis(10);
        }
        assert!(drag.let_go(document, now, Some(1.0)));
        let (mut places, mut told) = (Vec::new(), Vec::new());
        while drag.is_gliding() {
            assert!(drag.glide(document, now));
            places.push(document.shift.map(|(_, at)| at.round()));
            // The app hears after the page is drawn.
            told.extend(document.take_events().into_iter().map(|event| event.value));
            now += Duration::from_millis(40);
        }
        (places, told)
    }

    #[test]
    fn what_has_another_beside_it_glides_there_and_is_swiped_as_it_is_there() {
        let (mut document, one) = page();
        document.set_attribute(one, "data-swipe-ways", "left").unwrap();
        let (places, told) = let_go(&mut document, &[-40.0, -40.0]);
        assert_eq!(told, ["left"]);
        let first = places[0].unwrap();
        assert!((-81.0..=-79.0).contains(&first), "it goes on from where it is: {places:?}");
        let on = |pair: &[Option<f32>]| pair[1].is_none() || pair[1] <= pair[0];
        assert!(places.windows(2).all(on), "{places:?}");
        assert_eq!(places[places.len() - 2..], [Some(-200.0), None], "until its app has heard");
    }

    #[test]
    fn it_goes_back_from_too_near_and_the_way_there_is_nothing() {
        let (mut document, one) = page();
        document.set_attribute(one, "data-swipe-ways", "left").unwrap();
        for moves in [&[-20.0, -1.0, -1.0, -1.0, -1.0][..], &[90.0, 60.0]] {
            let (places, told) = let_go(&mut document, moves);
            assert!(told.is_empty() && places.last() == Some(&None), "{places:?}");
        }
        let (places, _) = let_go(&mut document, &[90.0, 60.0]);
        assert_eq!(places[0], Some(50.0), "a third as far as the finger");
        // Nor where nothing moves by itself.
        let (mut drag, fonts) = (Drag::default(), &mut Fonts::new());
        drag.moved(&mut document, viewport(), fonts, (170.0, 22.0), (150.0, 0.0));
        assert!(drag.let_go(&mut document, Instant::now(), None) && !drag.is_gliding());
        assert_eq!((document.shift, document.take_events().len()), (None, 0));
    }

    #[test]
    fn a_quick_finger_swipes_it_however_near() {
        let (mut document, one) = page();
        document.set_attribute(one, "data-swipe-ways", "left right").unwrap();
        assert_eq!(let_go(&mut document, &[12.0, 12.0]).1, ["right"]);
        let mut back = vec![-60.0, -60.0];
        back.extend([0.0; 8]);
        back.extend([12.0; 4]);
        assert!(let_go(&mut document, &back).1.is_empty(), "flung back");
    }

    #[test]
    fn a_row_with_nothing_beside_it_is_swiped_at_once_and_glides_back_from_near() {
        let (mut document, _) = page();
        let (mut drag, fonts) = (Drag::default(), &mut Fonts::new());
        drag.moved(&mut document, viewport(), fonts, (100.0, 22.0), (-90.0, 0.0));
        assert!(drag.let_go(&mut document, Instant::now(), Some(1.0)) && !drag.is_gliding());
        assert_eq!((document.shift, document.take_events().len()), (None, 1));
        let (places, told) = let_go(&mut document, &[-40.0]);
        assert!(places[0] == Some(-40.0) && places.len() > 2 && told.is_empty(), "{places:?}");
    }

    #[test]
    fn a_list_at_its_top_is_drawn_down_and_one_away_from_it_scrolls() {
        let (mut document, _) = page();
        let list = document.element_by_id("list").unwrap();
        document.listen(list, "pull").unwrap();
        let fonts = &mut Fonts::new();
        let mut go = |document: &mut Document, moves: &[f32]| {
            let mut drag = Drag::default();
            for by in moves {
                drag.moved(document, viewport(), fonts, (50.0, 30.0 + by), (0.0, *by));
            }
            drag.released(document);
            let said = document.take_events().into_iter().filter(|event| event.kind == "pull");
            said.map(|event| event.value).collect::<Vec<_>>()
        };
        assert_eq!(go(&mut document, &[12.0, 8.0, -30.0]), ["12.0", "20.0", "0.0", "up"]);
        let down = |document: &Document| document.scroll.get(&list).map_or(0.0, |at| at.1);
        assert!(down(&document) <= 0.0, "nothing of it was scrolled");
        assert!(go(&mut document, &[-20.0]).is_empty() && down(&document) > 0.0);
        assert!(go(&mut document, &[10.0]).is_empty(), "it scrolls to its top");
        assert!(down(&document) > 0.0);
    }

    fn told(document: &mut Document) -> Vec<(String, String, (f32, f32))> {
        let events = document.take_events().into_iter();
        events.map(|event| (event.kind, event.value, (event.x, event.y))).collect()
    }

    #[test]
    fn what_listens_for_a_finger_has_it_from_when_it_is_put_down_until_it_is_lifted() {
        let (mut document, one) = page();
        let (mut drag, fonts) = (Drag::default(), &mut Fonts::new());
        assert!(!drag.put(&mut document, viewport(), fonts, (50.0, 10.0)), "none listens");
        document.listen(one, "finger").unwrap();
        assert!(drag.put(&mut document, viewport(), fonts, (50.0, 10.0)));
        assert!(drag.has_finger());
        let said = |kind: &str, value: &str, at| (kind.to_owned(), value.to_owned(), at);
        assert_eq!(told(&mut document), [said("finger", "0.2500 0.2500", (50.0, 10.0))]);
        // A pixel's move is told too, and one far to its left; the row,
        // which listens for swipes, is not swiped.
        drag.moved(&mut document, viewport(), fonts, (49.0, 10.0), (-1.0, 0.0));
        drag.moved(&mut document, viewport(), fonts, (-90.0, 60.0), (-139.0, 50.0));
        let moves = [
            said("finger", "0.2500 0.2450", (49.0, 10.0)),
            said("finger", "1.0000 0.0000", (-90.0, 60.0)),
        ];
        assert_eq!(told(&mut document), moves);
        assert_eq!(document.shift, None);
        // The row put elsewhere as it is held: it is told of where it was.
        document.set_attribute(one, "style", "margin-left: 100px").unwrap();
        crate::lay_out(&mut document, viewport(), fonts, &images());
        drag.moved(&mut document, viewport(), fonts, (60.0, 20.0), (150.0, -40.0));
        assert_eq!(told(&mut document), [said("finger", "0.5000 0.3000", (60.0, 20.0))]);
        assert!(drag.released(&mut document));
        assert_eq!(told(&mut document), [said("finger", "up", (0.0, 0.0))]);
        assert!(!drag.has_finger());
    }

    #[test]
    fn a_finger_taken_away_is_told_as_lifted_and_a_button_in_it_keeps_its_tap() {
        let (mut document, one) = page();
        document.listen(one, "finger").unwrap();
        let (mut drag, fonts) = (Drag::default(), &mut Fonts::new());
        assert!(drag.put(&mut document, viewport(), fonts, (5.0, 10.0)));
        assert!(drag.taken(&mut document));
        assert_eq!(told(&mut document).last().unwrap().1, "up");
        assert!(!drag.taken(&mut document), "once");
        let bold = document.query_all(one, "b")[0];
        document.listen(bold, "click").unwrap();
        assert!(!drag.put(&mut document, viewport(), fonts, (5.0, 10.0)));
        // A row it was moving is put back, unswiped.
        document.unlisten(one, "finger").unwrap();
        drag.moved(&mut document, viewport(), fonts, (150.0, 10.0), (100.0, 0.0));
        assert_eq!(document.shift, Some((one, 100.0)));
        assert!(drag.taken(&mut document));
        assert_eq!((document.shift, document.take_events().len()), (None, 0));
    }

    #[test]
    fn two_fingers_are_told_as_they_come_apart_and_end_what_one_did() {
        let (mut document, one) = page();
        let (mut drag, fonts) = (Drag::default(), &mut Fonts::new());
        let fingers = |apart: f32| [(50.0, 20.0), (50.0 + apart, 20.0)];
        assert!(!drag.pinched(&mut document, viewport(), fonts, fingers(40.0)), "none listens");
        document.listen(one, "pinch").unwrap();
        drag.moved(&mut document, viewport(), fonts, (50.0, 20.0), (20.0, 0.0));
        assert_eq!(document.shift, Some((one, 20.0)));
        assert!(drag.pinched(&mut document, viewport(), fonts, fingers(40.0)));
        assert_eq!(document.shift, None);
        assert!(drag.pinched(&mut document, viewport(), fonts, fingers(80.0)));
        assert!(!drag.moved(&mut document, viewport(), fonts, (60.0, 20.0), (10.0, 0.0)));
        assert!(drag.released(&mut document));
        let said = |value: &str, at| ("pinch".to_owned(), value.to_owned(), at);
        let apart = [said("1.0000 0.00", (70.0, 20.0)), said("2.0000 0.00", (90.0, 20.0))];
        assert_eq!(told(&mut document), [&apart[..], &[said("up", (0.0, 0.0))]].concat());
    }

    #[test]
    fn two_fingers_turned_say_how_far_past_half_a_turn_and_whichever_is_first() {
        let (mut document, one) = page();
        document.listen(one, "pinch").unwrap();
        let (mut drag, fonts) = (Drag::default(), &mut Fonts::new());
        let mut turned = |degrees: f32, swapped: bool| {
            let (down, across) = degrees.to_radians().sin_cos();
            let mut fingers = [
                (50.0 - across * 15.0, 20.0 - down * 15.0),
                (50.0 + across * 15.0, 20.0 + down * 15.0),
            ];
            if swapped {
                fingers.reverse();
            }
            drag.pinched(&mut document, viewport(), fonts, fingers);
            told(&mut document).remove(0).1
        };
        assert_eq!(turned(170.0, false), "1.0000 0.00");
        assert_eq!(turned(200.0, false), "1.0000 30.00");
        assert_eq!(turned(230.0, true), "1.0000 60.00");
        for degrees in [280.0, 330.0, 380.0] {
            turned(degrees, true);
        }
        assert_eq!(turned(430.0, false), "1.0000 260.00");
        assert_eq!(turned(400.0, false), "1.0000 230.00", "and back");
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
