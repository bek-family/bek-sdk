//! What of a page moves by itself (`transition`, `animation` in its CSS): the
//! time it moves by, and when the page is next to be drawn for it.

use std::time::{Duration, Instant};

use bek_dom::{Clock, Document};

use crate::turn::{self, Turning};

/// How long a frame stays on a screen, about; and how long after the first
/// frame of a movement the second may come and be in time.
const FRAME: Duration = Duration::from_millis(16);
const LATE: Duration = Duration::from_millis(34);

/// The time a page moves by, from when it was made on.
#[derive(Clone, Debug)]
pub struct Moves {
    began: Instant,
    /// When the page was last told the time, and whether something began to
    /// move then.
    told: Instant,
    begins: bool,
    /// Whether something moved as the page was last drawn.
    moving: bool,
    /// The page a finger turns back, which has its time from that; and the
    /// moment the page was last told.
    turning: Turning,
    moment: Duration,
}

impl Moves {
    #[must_use]
    pub fn new(now: Instant) -> Self {
        let (turning, moment) = (Turning::default(), Duration::ZERO);
        Self { began: now, told: now, begins: false, moving: false, turning, moment }
    }

    /// The time told to a page about to be drawn, each time it is. Each
    /// movement takes `pace` times as long as its sheet says; with none,
    /// nothing moves, and the page is as it ends: for who wants no motion,
    /// and where time stands still. The first frame of a movement takes the
    /// longest, as the page was changed for it: the time that took is not
    /// counted, or it would begin with a leap. While a finger turns the page
    /// back, its time goes as the finger does.
    pub fn tell(&mut self, document: &mut Document, now: Instant, pace: Option<f32>) {
        let since = now.saturating_duration_since(self.told);
        if std::mem::take(&mut self.begins) && since > LATE {
            self.began += since.saturating_sub(FRAME);
        }
        self.told = now;
        if let Some(moment) = self.turning.moment(document, now, pace) {
            // Let go, it goes on from there.
            self.began = now.checked_sub(moment).unwrap_or(self.began);
            self.moment = moment;
        } else {
            self.moment = now.saturating_duration_since(self.began);
        }
        let now = self.moment;
        document.set_clock(pace.map(|pace| Clock { now, pace }));
    }

    /// When a page, as it was just drawn, is next to be drawn for what moves
    /// on it: no later than it was, while something does; none when nothing
    /// does, or none of it is seen. A page is asked again after each drawing
    /// only: until then it is the same.
    #[must_use]
    pub fn next(&mut self, document: &Document) -> Option<Instant> {
        let next = match turn::draws(document, self.moment) {
            Some(draws) => draws.then_some(self.told),
            None => document.moves_at().and_then(|at| self.began.checked_add(at)),
        };
        let moving = next.is_some_and(|next| next <= self.told);
        self.begins = moving && !self.moving;
        self.moving = moving;
        next
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bek_dom::ROOT;
    use render::{Canvas, Color, Fonts};

    use super::*;
    use crate::{Drawn, Images, Viewport};

    #[test]
    fn a_page_asks_to_be_drawn_while_something_moves_and_then_no_more() {
        let mut document = Document::new();
        document.set_markup(ROOT, "<div id='a'></div>").unwrap().unwrap();
        let sheet = "body { margin: 0 } div { width: 40px; height: 40px; background: #ff0000; \
                     transition: transform 100ms linear } .away { transform: translateX(100px) }";
        document.add_stylesheet(sheet).unwrap();
        let mut canvas = Canvas::new(200, 50);
        let viewport = Viewport::new(canvas.bounds(), false);
        let (mut fonts, images, mut drawn) = (Fonts::new(), Images::default(), Drawn::default());
        let start = Instant::now();
        let mut moves = Moves::new(start);
        let mut at = |document: &mut Document, ms, x| {
            let now = start + Duration::from_millis(ms);
            moves.tell(document, now, Some(1.0));
            let parts = (&mut canvas, &mut fonts, &images);
            let change = drawn.draw(document, viewport, parts, None, Color::WHITE);
            let next = moves.next(document).map(|next| (next - start).as_millis());
            (next, canvas.pixel(x, 20) == Some(Color::rgb(0xFF_00_00)), change.places.len())
        };
        assert_eq!(at(&mut document, 0, 20), (None, true, 1));
        let node = document.element_by_id("a").unwrap();
        document.set_attribute(node, "class", "away").unwrap();
        assert_eq!(at(&mut document, 10, 20).0, Some(10));
        assert_eq!(at(&mut document, 26, 20).0, Some(26));
        assert_eq!(at(&mut document, 60, 70), (Some(60), true, 1), "halfway");
        assert!(!at(&mut document, 60, 30).1, "no longer where it was");
        assert_eq!(at(&mut document, 110, 120), (None, true, 1), "there");
        assert_eq!(at(&mut document, 500, 120).2, 0, "nothing is drawn for nothing");
        // Its second frame half a second late: it is where a second one is.
        document.set_attribute(node, "class", "").unwrap();
        at(&mut document, 1000, 120);
        assert_eq!(at(&mut document, 1500, 90), (Some(1500), true, 1));
        assert_eq!(at(&mut document, 1550, 40), (Some(1550), true, 1));
        assert_eq!(at(&mut document, 1590, 5), (None, true, 1));
    }
}
