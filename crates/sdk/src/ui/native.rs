//! Bek UI's widgets in a program of its own, not an app of the phone's: a
//! desktop's shell and its settings, whose pages are drawn by the program
//! that has their state. The tree they are put on is the program's
//! ([`Dom`]), and so are the events told back.

use super::app::{App, Runtime};
pub use super::dom::{Dom, Id};
use super::patch::LEFT;

/// What happened on a page, as its tree tells it.
#[derive(Clone, Copy, Debug)]
pub struct Happened<'a> {
    pub kind: &'a str,
    /// Where it happened, and the element that listened for it.
    pub target: Id,
    pub current: Id,
    pub value: &'a str,
    pub x: f32,
    pub y: f32,
}

impl Happened<'_> {
    /// What the message of a widget is made of: where, for what is told by
    /// its place.
    fn said(&self) -> String {
        match self.kind {
            "click" => format!("{} {}", self.x, self.y),
            "point" | "hold" | "finger" | "pinch" => {
                format!("{} {} {}", self.value, self.x, self.y)
            }
            _ => self.value.to_owned(),
        }
    }
}

/// An [`App`] of widgets on a page of the program's.
pub struct Shown<A: App> {
    runtime: Runtime<A>,
}

impl<A: App> Shown<A> {
    /// `app` put on the page.
    pub fn new(app: A, dom: &mut impl Dom) -> Self {
        let mut runtime = Runtime::of(app);
        runtime.render(dom);
        Self { runtime }
    }

    /// Its state.
    #[must_use]
    pub fn app(&self) -> &A {
        &self.runtime.app
    }

    /// Its state changed by `change`, and its page where it then differs.
    pub fn change<T>(&mut self, dom: &mut impl Dom, change: impl FnOnce(&mut A) -> T) -> T {
        let result = change(&mut self.runtime.app);
        self.runtime.render(dom);
        result
    }

    /// What happened on its page told to it, and the page made again if
    /// that changed its state. Whether it did.
    pub fn tell<'a>(
        &mut self,
        dom: &mut impl Dom,
        events: impl IntoIterator<Item = Happened<'a>>,
    ) -> bool {
        let mut changed = false;
        for event in events {
            changed |= self.runtime.happened(dom, &event);
        }
        if changed {
            self.runtime.render(dom);
        }
        changed
    }
}

impl<A: App> Runtime<A> {
    /// One thing that happened on the page given to the app; whether it made
    /// a message.
    pub(super) fn happened(&mut self, dom: &mut impl Dom, event: &Happened<'_>) -> bool {
        if event.kind == LEFT && self.has_left(dom, event.target) {
            return false;
        }
        self.answer(event.kind, (event.target, event.current), &event.said())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::Node;
    use crate::ui::patch::tests::Recorded;

    /// A switch and what it is.
    #[derive(Default)]
    struct Sound(bool);

    impl App for Sound {
        type Msg = bool;

        fn view(&self) -> Node<bool> {
            let words = if self.0 { "on" } else { "off" };
            Node::new("button").text(words).on_tap(!self.0)
        }

        fn update(&mut self, message: bool) {
            self.0 = message;
        }
    }

    #[test]
    fn a_program_shows_widgets_on_a_page_of_its_own() {
        let mut dom = Recorded::default();
        let mut shown = Shown::new(Sound(true), &mut dom);
        assert!(dom.calls.contains(&"text #2 \"on\"".to_owned()), "{:?}", dom.calls);
        let tap = Happened { kind: "click", target: 2, current: 2, value: "", x: 1.0, y: 2.0 };
        assert!(shown.tell(&mut dom, [tap]));
        assert!(!shown.app().0);
        dom.calls.clear();
        shown.change(&mut dom, |sound| sound.0 = true);
        assert_eq!(dom.calls, ["text #2 \"on\""]);
    }
}
