//! A tap's ripple, as Android draws one: a circle that spreads from where
//! the finger was lifted over the control it lands on, within that
//! control's rounded box, and fades, in two fifths of a second. A field
//! takes none, as a phone's does not: the keyboard says it was tapped.

use std::time::{Duration, Instant};

use bek_dom::{Document, Node, NodeId, ROOT, paint};
use render::{Canvas, Color, Corners, Fonts, Rect};

use crate::Viewport;

/// How long a ripple lasts.
pub const LASTS: Duration = Duration::from_millis(400);
/// How far along it begins to fade.
const FADES_FROM: f32 = 0.45;
/// Its ink: dark over a light page, light over a dark one.
const ON_LIGHT: Color = Color::argb(0x1F_00_00_00);
const ON_DARK: Color = Color::argb(0x29_FF_FF_FF);

/// A ripple under way: on which control, from where on the screen, and
/// since when.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ripple {
    control: NodeId,
    from: (f32, f32),
    began: Instant,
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
        let under = crate::element_at(document, viewport, fonts, at)?;
        let control = control_of(document, under)?;
        Some(Self { control, from: at, began: now })
    }

    /// Whether it still shows at `now`.
    #[must_use]
    pub fn showing(&self, now: Instant) -> bool {
        now < self.began + LASTS
    }

    /// Drawn as it is at `now` over the page already on `canvas`, within
    /// the page and the control's box.
    pub fn draw(&self, document: &Document, viewport: Viewport, canvas: &mut Canvas, now: Instant) {
        let along = now.saturating_duration_since(self.began).as_secs_f32() / LASTS.as_secs_f32();
        if along >= 1.0 {
            return;
        }
        let Some(rect) = crate::on_screen(document, self.control, viewport) else {
            return;
        };
        let corners = document.computed(self.control).map_or([0.0; 4], |style| {
            let boxed = bek_dom::layout::Rect { x: 0.0, y: 0.0, w: rect.width, h: rect.height };
            paint::radii(style, &boxed)
        });
        let farthest = [(rect.x, rect.y), (rect.right(), rect.y), (rect.x, rect.bottom())]
            .into_iter()
            .chain([(rect.right(), rect.bottom())])
            .map(|(x, y)| (x - self.from.0).hypot(y - self.from.1))
            .fold(0.0, f32::max);
        let spread = farthest * (1.0 - (1.0 - along).powi(3));
        let ink = if viewport.dark { ON_DARK } else { ON_LIGHT };
        let fade = if along < FADES_FROM { 1.0 } else { (1.0 - along) / (1.0 - FADES_FROM) };
        let ink = ink.with_alpha((f32::from(ink.alpha) * fade).round() as u8);
        canvas.push_clip(viewport.rect);
        canvas.push_clip_rounded(rect, Corners(corners));
        let circle =
            Rect::new(self.from.0 - spread, self.from.1 - spread, spread * 2.0, spread * 2.0);
        canvas.fill(circle, spread, ink);
        canvas.pop_clip();
        canvas.pop_clip();
    }
}

/// The element that takes a tap on `under`: it, or the nearest one around
/// it that listens for clicks or is a control (a button, a link, a check
/// box, a choice); none when a field is reached first, or the page itself.
fn control_of(document: &Document, under: NodeId) -> Option<NodeId> {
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
        Viewport { rect: Rect::new(0.0, 0.0, 200.0, 100.0), dark: false }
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
