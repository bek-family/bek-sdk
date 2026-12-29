//! A touch's ripple, as Android draws one: a circle that spreads from where
//! the finger is over the control under it, within that control's rounded
//! box, and fades. A tap's takes two fifths of a second; one of a finger
//! still down spreads and stays until the finger is lifted or scrolls, and
//! then fades. A field takes none, as a phone's does not: the keyboard says
//! it was tapped.

use std::time::{Duration, Instant};

use bek_dom::{Document, Node, NodeId, ROOT, paint};
use render::{Canvas, Color, Corners, Fonts, Rect};

use crate::Viewport;

/// How long a tap's ripple lasts.
pub const LASTS: Duration = Duration::from_millis(400);
/// How far along it begins to fade.
const FADES_FROM: f32 = 0.45;
/// How long one takes to spread under a finger still down; how long it
/// shows at least, however soon the finger is lifted; and how long it
/// takes to fade then.
const SPREADS: Duration = Duration::from_millis(200);
const SHOWS: Duration = Duration::from_millis(120);
const FADES: Duration = Duration::from_millis(220);
/// Its ink: dark over a light page, light over a dark one.
const ON_LIGHT: Color = Color::argb(0x1F_00_00_00);
const ON_DARK: Color = Color::argb(0x29_FF_FF_FF);

/// A ripple under way: on which control, from where on the screen, since
/// when, and what ends it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ripple {
    control: NodeId,
    from: (f32, f32),
    began: Instant,
    ends: Ends,
    /// Whether it is all there at once, and gone at once.
    still: bool,
}

/// What ends a ripple: its own time, as a tap's; or the finger, lifted
/// then, or not yet.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Ends {
    ByItself,
    Lifted(Option<Instant>),
}

impl Ripple {
    /// The ripple of a tap at `at` on the screen: on the element that takes
    /// the tap, or the nearest one around it that does; none on a field,
    /// or where nothing takes it.
    pub fn of_tap(
        document: &mut Document,
        viewport: Viewport,
        fonts: &mut Fonts,
        at: (f32, f32),
        now: Instant,
    ) -> Option<Self> {
        let control = control_at(document, viewport, fonts, at)?;
        Some(Self { control, from: at, began: now, ends: Ends::ByItself, still: false })
    }

    /// The ripple of a finger put down at `at` on the screen, until
    /// [`Ripple::lift`]; on what a tap there would be on.
    pub fn of_finger(
        document: &mut Document,
        viewport: Viewport,
        fonts: &mut Fonts,
        at: (f32, f32),
        now: Instant,
    ) -> Option<Self> {
        let ripple = Self::of_tap(document, viewport, fonts, at, now)?;
        Some(Self { ends: Ends::Lifted(None), ..ripple })
    }

    /// The same for who has nothing move: all of the control inked while
    /// the finger is on it, and none of it after.
    #[must_use]
    pub fn at_once(self) -> Self {
        Self { still: true, ..self }
    }

    /// The finger lifted at `now`, or taken to scroll: it fades.
    pub fn lift(&mut self, now: Instant) {
        if self.ends == Ends::Lifted(None) {
            self.ends = Ends::Lifted(Some(now.max(self.began + SHOWS)));
        }
    }

    /// Whether it still shows at `now`.
    #[must_use]
    pub fn showing(&self, now: Instant) -> bool {
        match self.ends {
            Ends::ByItself => now < self.began + LASTS,
            Ends::Lifted(lifted) => {
                let fades = if self.still { Duration::ZERO } else { FADES };
                lifted.is_none_or(|lifted| now < lifted + fades)
            }
        }
    }

    /// Whether it looks otherwise at `now` than it will a moment after:
    /// one spread under a finger that stays does not.
    #[must_use]
    pub fn changing(&self, now: Instant) -> bool {
        self.showing(now) && (self.ends != Ends::Lifted(None) || now < self.began + SPREADS)
    }

    /// How far it has spread at `now`, and how much of its ink it has.
    fn progress(&self, now: Instant) -> (f32, f32) {
        if self.still {
            return (1.0, 1.0);
        }
        let part = |since: Instant, took: Duration| {
            (now.saturating_duration_since(since).as_secs_f32() / took.as_secs_f32()).min(1.0)
        };
        match self.ends {
            Ends::ByItself => {
                let along = part(self.began, LASTS);
                let ink = if along < FADES_FROM { 1.0 } else { (1.0 - along) / (1.0 - FADES_FROM) };
                (along, ink)
            }
            Ends::Lifted(lifted) => {
                let ink = lifted.map_or(1.0, |lifted| 1.0 - part(lifted, FADES));
                (part(self.began, SPREADS), ink)
            }
        }
    }

    /// Where on the screen it may be seen; none when its control is not there.
    #[must_use]
    pub fn area(&self, document: &Document, viewport: Viewport) -> Option<Rect> {
        area(document, self.control, viewport).map(|(rect, _)| rect.outset(1.0))
    }

    /// Drawn as it is at `now` over the page already on `canvas`, within
    /// the page and the control's box (a card's row's: the card's width).
    pub fn draw(&self, document: &Document, viewport: Viewport, canvas: &mut Canvas, now: Instant) {
        if !self.showing(now) {
            return;
        }
        let (along, fade) = self.progress(now);
        let Some((rect, within)) = area(document, self.control, viewport) else {
            return;
        };
        let farthest = [(rect.x, rect.y), (rect.right(), rect.y), (rect.x, rect.bottom())]
            .into_iter()
            .chain([(rect.right(), rect.bottom())])
            .map(|(x, y)| (x - self.from.0).hypot(y - self.from.1))
            .fold(0.0, f32::max);
        let spread = farthest * (1.0 - (1.0 - along).powi(3));
        let ink = if viewport.dark { ON_DARK } else { ON_LIGHT };
        let ink = ink.with_alpha((f32::from(ink.alpha) * fade).round() as u8);
        let circle = Rect::centered(self.from.0, self.from.1, spread * 2.0);
        let mut shapes = vec![(viewport.rect, Corners::default())];
        shapes.extend(within);
        shapes.push((circle, Corners::all(spread)));
        canvas.ink(ink, &shapes);
    }
}

/// Where a ripple on `control` spreads, on the screen, and the shapes it is
/// within. A square control that fills a rounded card's width but its sides
/// (a card's row, its hairline within the sides) ripples the card's width,
/// within the card's corners, as a phone's list does; another, its own box
/// within its own corners.
fn area(
    document: &Document,
    control: NodeId,
    viewport: Viewport,
) -> Option<(Rect, Vec<(Rect, Corners)>)> {
    let rect = crate::on_screen(document, control, viewport)?;
    let corners = corners_of(document, control, rect, viewport);
    let own = (rect, Corners(corners));
    let card = document.parent(control).filter(|card| *card != ROOT).and_then(|card| {
        let around = crate::on_screen(document, card, viewport)?;
        let rounded = corners_of(document, card, around, viewport);
        let (left, right) = (rect.x - around.x, around.right() - rect.right());
        let inset = left > 0.5 && (left - right).abs() < 1.0 && left <= viewport.factor() * 24.0;
        let fills = corners.iter().all(|radius| *radius == 0.0) && rounded.iter().any(|r| *r > 0.0);
        (inset && fills).then_some((around, rounded))
    });
    match card {
        Some((around, rounded)) => {
            let wide = Rect::new(around.x, rect.y, around.width, rect.height);
            Some((wide, vec![(wide, Corners::default()), (around, Corners(rounded))]))
        }
        None => Some((rect, vec![own])),
    }
}

/// The corners of `id`'s box, on the screen at `rect`, as large as the
/// screen draws them.
fn corners_of(document: &Document, id: NodeId, rect: Rect, viewport: Viewport) -> [f32; 4] {
    document.computed(id).map_or([0.0; 4], |style| {
        let scale = viewport.factor();
        let (w, h) = (rect.width / scale, rect.height / scale);
        let boxed = bek_dom::layout::Rect { x: 0.0, y: 0.0, w, h };
        paint::radii(style, &boxed).map(|radius| radius * scale)
    })
}

/// The element that takes a tap at `at` on the screen, as its ripple is
/// on; none on a field, or where nothing takes it.
pub fn control_at(
    document: &mut Document,
    viewport: Viewport,
    fonts: &mut Fonts,
    at: (f32, f32),
) -> Option<NodeId> {
    let under = crate::element_at(document, viewport, fonts, at)?;
    control_of(document, under)
}

/// The element that takes a tap on `under`: the row of a switch, which is
/// its label; or it, or the nearest one around it that listens for clicks
/// or is a control (a button, a link, a check box, a choice); none when a
/// field is reached first, or the page itself.
fn control_of(document: &Document, under: NodeId) -> Option<NodeId> {
    // A row of a switch is its label: it ripples, the switch and all.
    if let Some((row, _)) = crate::row_switch(document, under) {
        return Some(row);
    }
    let mut at = Some(under);
    while let Some(id) = at.filter(|id| *id != ROOT) {
        let element = document.node(id).and_then(Node::element);
        if let Some(element) = element {
            if element.is_field() {
                return None;
            }
            let control = element.is_checkbox()
                || element.is_radio()
                || element.is_select()
                || matches!(element.tag.as_str(), "button" | "a");
            if control || element.listeners.iter().any(|kind| kind == "click") {
                return Some(id);
            }
        }
        at = document.parent(id);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Images, draw};

    /// A page of a rounded button over a field, on a light page.
    fn page() -> Document {
        let mut document = Document::new();
        let markup = "<button id='go'><b>Go</b></button><input id='name'>";
        document.set_markup(ROOT, markup).unwrap().unwrap();
        let sheet = "body { margin: 0; background: #ffffff; } \
                     button { display: block; width: 200px; height: 60px; border: 0; \
                              border-radius: 30px; background: #ffffff; padding: 0; } \
                     input { display: block; width: 200px; height: 40px; }";
        document.add_stylesheet(sheet).unwrap();
        document
    }

    fn viewport() -> Viewport {
        Viewport::new(Rect::new(0.0, 0.0, 200.0, 100.0), false)
    }

    fn drawn(document: &mut Document) -> Canvas {
        let mut canvas = Canvas::new(200, 100);
        draw(document, viewport(), &mut canvas, &mut Fonts::new(), &Images::default());
        canvas
    }

    #[test]
    fn a_tap_on_a_buttons_words_ripples_the_button_within_its_corners() {
        let mut document = page();
        let mut canvas = drawn(&mut document);
        let now = Instant::now();
        let ripple =
            Ripple::of_tap(&mut document, viewport(), &mut Fonts::new(), (100.0, 30.0), now)
                .expect("the button takes it");
        assert_eq!(Some(ripple.control), document.element_by_id("go"));
        ripple.draw(&document, viewport(), &mut canvas, now + LASTS / 2);
        let middle = canvas.pixel(100, 30).unwrap();
        assert!(middle.red < 0xFF, "darker where the finger was: {middle:?}");
        assert_eq!(canvas.pixel(1, 1), Some(Color::WHITE), "the rounded corner is not");
        assert!(ripple.showing(now + LASTS / 2) && !ripple.showing(now + LASTS));
    }

    #[test]
    fn a_tap_is_taken_by_the_button_around_its_words_and_not_by_a_field() {
        let mut document = page();
        drawn(&mut document);
        let mut taken = |at| control_at(&mut document, viewport(), &mut Fonts::new(), at);
        let (button, field) = (taken((100.0, 30.0)), taken((100.0, 80.0)));
        assert_eq!(button, document.element_by_id("go"));
        assert_eq!(field, None);
    }

    #[test]
    fn a_cards_row_ripples_the_cards_width_within_its_corners() {
        let mut document = Document::new();
        let markup = "<section id='card'><div id='row'>Row</div></section>";
        document.set_markup(ROOT, markup).unwrap().unwrap();
        let sheet = "body { margin: 0; background: #ffffff; } \
                     section { display: block; margin: 0; padding: 0 14px; \
                               border-radius: 18px; background: #ffffff; } \
                     div { display: block; height: 60px; }";
        document.add_stylesheet(sheet).unwrap();
        let row = document.element_by_id("row").unwrap();
        document.listen(row, "click").unwrap();
        let mut canvas = drawn(&mut document);
        let now = Instant::now();
        let mut ripple =
            Ripple::of_finger(&mut document, viewport(), &mut Fonts::new(), (100.0, 30.0), now)
                .expect("the row takes it");
        assert_eq!(Some(ripple.control), Some(row));
        ripple.lift(now + SPREADS);
        ripple.draw(&document, viewport(), &mut canvas, now + SPREADS);
        let darker = |x, y| canvas.pixel(x, y).unwrap().red < 0xFF;
        assert!(darker(4, 30), "out to the card's side, past the row's");
        assert!(darker(196, 30), "and to its other side");
        assert!(!darker(1, 1), "not out of the card's rounded corner");
    }

    #[test]
    fn a_fingers_ripple_stays_until_it_is_lifted_and_then_fades() {
        let mut document = page();
        drawn(&mut document);
        let now = Instant::now();
        let at = (100.0, 30.0);
        let mut ripple =
            Ripple::of_finger(&mut document, viewport(), &mut Fonts::new(), at, now).unwrap();
        let later = now + Duration::from_secs(5);
        assert!(ripple.changing(now) && ripple.showing(later));
        assert!(!ripple.changing(later), "spread, it stays as it is");
        let mut canvas = drawn(&mut document);
        ripple.draw(&document, viewport(), &mut canvas, later);
        assert!(canvas.pixel(30, 30).unwrap().red < 0xFF, "over all of the button");
        ripple.lift(later);
        assert!(ripple.showing(later + FADES / 2) && !ripple.showing(later + FADES));
    }

    #[test]
    fn for_who_has_nothing_move_it_is_all_there_at_once_and_gone_at_once() {
        let (mut document, now) = (page(), Instant::now());
        let bare = drawn(&mut document);
        let fonts = &mut Fonts::new();
        let ripple = Ripple::of_finger(&mut document, viewport(), fonts, (100.0, 30.0), now);
        let mut ripple = ripple.expect("the button's").at_once();
        let mut shown = |at: Instant, ripple: &Ripple| {
            let mut canvas = drawn(&mut document);
            ripple.draw(&document, viewport(), &mut canvas, at);
            canvas.rgba().to_vec()
        };
        let first = shown(now, &ripple);
        assert_ne!(first, bare.rgba());
        assert_eq!(first, shown(now + SPREADS, &ripple));
        ripple.lift(now + SPREADS);
        assert!(!ripple.showing(now + SPREADS));
    }

    #[test]
    fn a_quick_taps_ripple_is_still_seen() {
        let mut document = page();
        drawn(&mut document);
        let now = Instant::now();
        let at = (100.0, 30.0);
        let mut ripple =
            Ripple::of_finger(&mut document, viewport(), &mut Fonts::new(), at, now).unwrap();
        ripple.lift(now);
        assert!(ripple.showing(now + SHOWS + FADES / 2));
    }

    #[test]
    fn a_field_and_a_place_nothing_takes_have_no_ripple() {
        let mut document = page();
        drawn(&mut document);
        let fonts = &mut Fonts::new();
        let now = Instant::now();
        assert_eq!(Ripple::of_tap(&mut document, viewport(), fonts, (100.0, 80.0), now), None);
        let mut bare = Document::new();
        bare.set_markup(ROOT, "<p>Words</p>").unwrap().unwrap();
        drawn(&mut bare);
        assert_eq!(Ripple::of_tap(&mut bare, viewport(), fonts, (10.0, 10.0), now), None);
    }
}
