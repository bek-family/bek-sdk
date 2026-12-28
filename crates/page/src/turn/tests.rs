//! A page turned back by a finger: where it is as the finger goes, how it
//! goes on once let go, and what its app is told.

use bek_dom::ROOT;
use render::{Canvas, Fonts, Rect};

use super::*;
use crate::{Drag, Images, Moves, Viewport, Way};

/// A page 200 pixels wide over another, with a field, a strip that scrolls
/// sideways and a list on it.
const MARKUP: &str = "<div id='under'></div>\
    <div id='page'><input id='field'><div id='strip'><p></p></div>\
    <div id='list' data-scroll-blurs='1'><i></i></div></div>";
const SHEET: &str = "body { margin: 0; } #under, #page { position: fixed; inset: 0; } \
    #under { transition: opacity 200ms linear; opacity: 0; } #under.shown { opacity: 1; } \
    @keyframes leaves { to { transform: translateX(100%); } } \
    #page.leaves { animation: leaves 200ms linear forwards; } \
    input { display: block; height: 20px; padding: 0; border: 0; min-height: 0; margin: 0; } p, i { display: block; width: 900px; height: 20px; } \
    #strip { overflow-x: auto; height: 20px; } i { width: 10px; height: 900px; } \
    #list { overflow-y: auto; height: 50px; }";

/// The page and its app, which answers what it is told as Chittak does.
struct Phone {
    document: Document,
    time: Moves,
    start: Instant,
    pace: Option<f32>,
    page: NodeId,
    answers: bool,
    told: Vec<String>,
}

impl Phone {
    fn new() -> Self {
        let mut document = Document::new();
        document.set_markup(ROOT, MARKUP).unwrap().unwrap();
        document.add_stylesheet(SHEET).unwrap();
        let page = document.element_by_id("page").unwrap();
        document.listen(page, "turn").unwrap();
        let start = Instant::now();
        let (time, told) = (Moves::new(start), Vec::new());
        let mut phone = Self { document, time, start, pace: Some(1.0), page, answers: true, told };
        phone.at(0);
        phone
    }

    /// Drawn so many milliseconds after the start, and its app told; whether
    /// it is to be drawn again at once.
    fn at(&mut self, millis: u64) -> bool {
        let now = self.start + Duration::from_millis(millis);
        self.time.tell(&mut self.document, now, self.pace);
        let (canvas, fonts) = (&mut Canvas::new(200, 100), &mut Fonts::new());
        crate::draw(&mut self.document, viewport(), canvas, fonts, &Images::default());
        let next = self.time.next(&self.document);
        for event in self.document.take_events() {
            let looks = (event.value == "begins").then_some(["leaves", "shown"]);
            let answered = self.answers && event.kind == "turn" && event.value != "away";
            for (at, id) in ["page", "under"].into_iter().enumerate().filter(|_| answered) {
                let element = self.document.element_by_id(id).unwrap();
                let look = looks.map_or("", |looks| looks[at]);
                self.document.set_attribute(element, "class", look).unwrap();
            }
            self.told.push(event.value);
        }
        next.is_some_and(|next| next <= now)
    }

    fn told(&mut self) -> Vec<String> {
        std::mem::take(&mut self.told)
    }

    /// How far right the page is, and how much of the one under it is seen.
    fn seen(&self) -> (f32, f32) {
        let is = |id: &str| {
            let id = self.document.element_by_id(id).unwrap();
            self.document.computed(id).unwrap()
        };
        let rect = bek_dom::layout::Rect { x: 0.0, y: 0.0, w: 200.0, h: 100.0 };
        let page = is("page").transform.matrix(bek_dom::transform::MIDDLE, &rect);
        (page.apply(0.0, 0.0).0.round(), (is("under").opacity * 100.0).round() / 100.0)
    }

    /// A finger put down that began to turn the page, its app having
    /// answered; as at 100 milliseconds.
    fn turned(&mut self) -> Finger {
        let mut finger = Finger::on(self.page);
        assert!(!self.moves(&mut finger, (20.0, 2.0), 80), "not yet");
        assert!(self.moves(&mut finger, (6.0, 1.0), 88));
        self.at(90);
        assert_eq!(self.told(), ["begins"]);
        self.at(100);
        finger
    }

    /// The finger moved by `by`, so many milliseconds after the start.
    fn moves(&mut self, finger: &mut Finger, by: (f32, f32), millis: u64) -> bool {
        finger.moved(&mut self.document, by, self.start + Duration::from_millis(millis))
    }

    fn lifts(&mut self, finger: Finger, taken: bool, millis: u64) -> bool {
        finger.lifted(&mut self.document, taken, self.start + Duration::from_millis(millis))
    }
}

fn viewport() -> Viewport {
    Viewport::new(Rect::new(0.0, 0.0, 200.0, 100.0), false)
}

#[test]
fn a_page_goes_with_the_finger_and_all_that_goes_with_it_too() {
    let mut phone = Phone::new();
    let mut finger = phone.turned();
    assert_eq!(phone.seen(), (0.0, 0.0), "it begins where it is");
    for (at, by, seen) in [(110, 50.0, (50.0, 0.25)), (400, 100.0, (150.0, 0.75))] {
        assert!(phone.moves(&mut finger, (by, 0.0), at));
        assert!(!phone.at(at), "nothing to draw until it moves again");
        assert_eq!(phone.seen(), seen);
    }
    // And back with it, no further left than it was.
    phone.moves(&mut finger, (-400.0, 0.0), 500);
    phone.at(500);
    assert_eq!((phone.seen(), phone.told()), ((0.0, 0.0), vec![]));
}

#[test]
fn let_go_past_a_third_it_goes_on_and_its_app_is_told_that_it_is_gone() {
    let mut phone = Phone::new();
    let mut finger = phone.turned();
    phone.moves(&mut finger, (100.0, 0.0), 110);
    phone.at(110);
    // Held still: by its place alone.
    assert!(phone.lifts(finger, false, 1000));
    assert!(phone.at(1000));
    assert_eq!(phone.seen(), (100.0, 0.5), "from where it is");
    // Half of its way takes half of 200 milliseconds, slowing.
    assert!(phone.at(1050));
    assert_eq!((phone.seen(), phone.told()), ((188.0, 0.94), vec![]));
    phone.at(1100);
    assert_eq!((phone.seen(), phone.told()), ((200.0, 1.0), vec!["away".to_owned()]));
    assert_eq!(phone.document.turn, None);
    // Its time is its own again.
    assert!(!phone.at(1200));
    assert_eq!(phone.told().len(), 0);
}

#[test]
fn let_go_sooner_it_goes_back_and_stays_there_until_its_app_has_answered() {
    let mut phone = Phone::new();
    let mut finger = phone.turned();
    phone.moves(&mut finger, (50.0, 0.0), 110);
    phone.at(110);
    phone.lifts(finger, false, 1000);
    phone.at(1000);
    assert_eq!(phone.seen(), (50.0, 0.25));
    // A quarter of 320 milliseconds is less than the least.
    assert!(phone.at(1060));
    assert_eq!(phone.seen().0, 6.0);
    phone.answers = false;
    for at in [1120, 1180] {
        assert!(phone.at(at));
        assert_eq!(phone.seen(), (0.0, 0.0));
    }
    assert_eq!(phone.told(), ["back"], "once");
    for id in ["page", "under"] {
        let element = phone.document.element_by_id(id).unwrap();
        phone.document.set_attribute(element, "class", "").unwrap();
    }
    phone.at(1200);
    assert!(!phone.at(1210));
    assert_eq!((phone.document.turn, phone.seen()), (None, (0.0, 0.0)));
    // It can be turned again.
    phone.answers = true;
    let mut finger = Finger::on(phone.page);
    phone.moves(&mut finger, (30.0, 0.0), 2000);
    phone.at(2000);
    assert_eq!(phone.told(), ["begins"]);
}

#[test]
fn a_finger_fast_enough_turns_it_however_little_it_went_and_one_taken_does_not() {
    for (taken, by, lifted, away) in [
        (false, 12.0, 118, true),
        (true, 12.0, 118, false),
        (false, 6.0, 118, false),
        (false, 12.0, 300, false),
    ] {
        let mut phone = Phone::new();
        let mut finger = phone.turned();
        for at in [102, 110] {
            phone.moves(&mut finger, (by, 1.0), at);
        }
        assert!(phone.lifts(finger, taken, lifted));
        let turn = phone.document.turn.unwrap();
        assert_eq!(turn.lifted, Some(away), "{by} each 8 milliseconds, lifted at {lifted}");
    }
}

#[test]
fn an_app_that_answers_late_or_never_is_told_what_became_of_it() {
    let mut phone = Phone::new();
    phone.answers = false;
    let mut finger = phone.turned();
    phone.moves(&mut finger, (100.0, 0.0), 110);
    phone.lifts(finger, false, 300);
    assert!(phone.at(120), "it is waited for");
    assert_eq!(phone.told().len(), 0);
    phone.at(400);
    assert_eq!((phone.told(), phone.document.turn), (vec!["away".to_owned()], None));
}

#[test]
fn where_nothing_moves_only_that_it_is_turned_is_told() {
    for (by, told) in [(70.0, vec!["away"]), (50.0, vec![])] {
        let mut phone = Phone::new();
        phone.pace = None;
        let mut finger = Finger::on(phone.page);
        phone.moves(&mut finger, (30.0, 0.0), 10);
        phone.moves(&mut finger, (by, 0.0), 20);
        phone.at(20);
        phone.lifts(finger, false, 500);
        phone.at(500);
        assert_eq!(
            (phone.told(), phone.document.turn),
            (told.iter().map(ToString::to_string).collect(), None)
        );
    }
}

#[test]
fn the_keyboard_is_put_away_as_a_page_begins_to_turn_and_as_such_a_list_is_scrolled() {
    let mut phone = Phone::new();
    let field = phone.document.element_by_id("field").unwrap();
    phone.document.user_focus(field);
    phone.turned();
    assert_eq!(phone.document.focused, None);
    let mut phone = Phone::new();
    phone.document.user_focus(field);
    let (mut drag, fonts) = (Drag::default(), &mut Fonts::new());
    // The list is at its top: it is scrolled no further, and yet.
    assert!(drag.moved(&mut phone.document, viewport(), fonts, (5.0, 70.0), (1.0, 12.0)));
    assert_eq!((drag.way(), phone.document.focused), (Some(Way::UpAndDown), None));
}

#[test]
fn what_scrolls_sideways_on_a_page_has_the_finger_first() {
    let mut phone = Phone::new();
    let fonts = &mut Fonts::new();
    let mut begun = |at: (f32, f32), by: (f32, f32)| {
        let mut drag = Drag::default();
        drag.moved(&mut phone.document, viewport(), fonts, at, by);
        drag
    };
    assert_eq!(begun((60.0, 30.0), (12.0, 1.0)).way(), Some(Way::Sideways), "on the strip");
    assert_eq!(begun((40.0, 60.0), (-12.0, 1.0)).way(), Some(Way::Sideways), "to the left");
    assert_eq!(begun((40.0, 60.0), (5.0, 12.0)).way(), Some(Way::UpAndDown));
    assert!(matches!(begun((40.0, 60.0), (12.0, 1.0)), Drag::Turning(_)));
    // One not said to be lifted goes back as another is put down.
    phone.document.turn = Some(Turn { element: phone.page, moved: 9.0, lifted: None });
    let mut drag = Drag::default();
    drag.moved(&mut phone.document, viewport(), fonts, (40.0, 60.0), (12.0, 1.0));
    assert_eq!(phone.document.turn.unwrap().lifted, Some(false));
    assert_eq!(drag.way(), Some(Way::Sideways), "one page at a time");
}
