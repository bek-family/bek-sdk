//! An app of widgets: its state, the page its view makes of it, and the
//! messages a person's acts make, which change the state, after which the
//! page is made again where it differs.

use std::any::Any;
use std::cell::RefCell;

use super::dom::{Dom, HostDom, Id};
use super::node::Node;
use super::patch::{self, Handlers, LEFT, Mounted};

/// An app written with widgets, as Flutter's are: a state, its view, and
/// what each message does to it.
pub trait App: Default + 'static {
    /// What a person's acts say to the app: a tap, a switch turned, text
    /// typed.
    type Msg: 'static;

    /// The page as the state is now.
    fn view(&self) -> Node<Self::Msg>;

    /// The state changed by `message`.
    fn update(&mut self, message: Self::Msg);

    /// The app's own look, besides Bek UI's and its `ui/style.css`: a
    /// stylesheet, or nothing.
    #[must_use]
    fn style() -> &'static str {
        ""
    }

    /// What Back says to the app now, if it takes Back; `None` leaves the
    /// app, as Back does.
    fn back(&self) -> Option<Self::Msg> {
        None
    }

    /// What the app reads of the phone (its store, its settings, …) read
    /// again, as the phone runs it, before it is given its page's events:
    /// whether its state changed. Nothing, by default.
    fn refresh(&mut self) -> bool {
        false
    }
}

/// An app running: its state, its page, what makes its messages, and
/// whether it listens for Back.
pub(crate) struct Runtime<A: App> {
    pub(crate) app: A,
    page: Option<Mounted>,
    handlers: Handlers<A::Msg>,
    back: bool,
    /// The phone's language the page was made in, made again in another.
    language: String,
    /// The field the keyboard was last given to, as the view asked.
    focused: Option<Id>,
}

impl<A: App> Runtime<A> {
    pub(crate) fn new() -> Self {
        let (page, handlers, language) = (None, Handlers::new(), String::new());
        Self { app: A::default(), page, handlers, back: false, language, focused: None }
    }

    /// The page made as the app's view says now.
    pub(crate) fn render(&mut self, dom: &mut impl Dom) {
        let view = self.app.view();
        let root = dom.root();
        let mut handlers = Handlers::new();
        let page = if let Some(old) = self.page.take() {
            patch::patch(dom, old, view, root, &mut handlers)
        } else {
            let mounted = patch::mount(dom, view, &mut handlers);
            dom.append(root, mounted.id);
            mounted
        };
        let wanted = page.wanting_focus();
        if wanted != self.focused {
            if let Some(field) = wanted {
                dom.focus(field);
            }
            self.focused = wanted;
        }
        self.page = Some(page);
        self.handlers = handlers;
        let wants_back = self.app.back().is_some();
        if wants_back != self.back {
            if wants_back {
                dom.listen(root, "back");
            } else {
                dom.unlisten(root, "back");
            }
            self.back = wants_back;
        }
    }

    /// The animation of `id` ended: whether it was going out, and is gone.
    fn has_left(&self, dom: &mut impl Dom, id: Id) -> bool {
        self.page.as_ref().is_some_and(|page| page.has_left(dom, id))
    }

    /// An event of `kind` that happened on `target` and was delivered to
    /// `current` with `value`: the message it makes given to the app.
    /// Whether it made one. One that happened on a control of its own
    /// inside `current` (a switch in a row) is that control's, not
    /// `current`'s too.
    pub(crate) fn answer(&mut self, kind: &str, (target, current): (Id, Id), value: &str) -> bool {
        if target != current && self.inside_another(target, current) {
            return false;
        }
        let message = if kind == "back" {
            self.app.back()
        } else {
            let handlers = self.handlers.get(&current);
            handlers
                .and_then(|own| own.iter().find(|(own_kind, _)| *own_kind == kind))
                .map(|(_, make)| make(value))
        };
        message.map(|message| self.app.update(message)).is_some()
    }

    /// Whether `target`, under `current`, is in a control between them (or
    /// is one).
    fn inside_another(&self, target: Id, current: Id) -> bool {
        let Some(path) = self.page.as_ref().and_then(|page| page.path_to(target)) else {
            return false;
        };
        let Some(at) = path.iter().position(|id| *id == current) else {
            return false;
        };
        let its = |id: &Id| self.handlers.get(id).is_some_and(|its| patch::is_control(its));
        path[at + 1..].iter().any(its)
    }
}

thread_local! {
    /// The app running, of whichever type `run!` named.
    static RUNTIME: RefCell<Option<Box<dyn Any>>> = const { RefCell::new(None) };
}

/// For `run!`: the app started, its look added (its `ui/style.css`, then
/// its `style`), its page made.
#[doc(hidden)]
pub fn start<A: App>() {
    if let Some(own) = crate::resource("ui/style.css") {
        crate::bek::host::dom::add_stylesheet(&own);
    }
    if !A::style().is_empty() {
        crate::bek::host::dom::add_stylesheet(A::style());
    }
    let mut runtime = Runtime::<A>::new();
    runtime.language = crate::i18n::language();
    runtime.app.refresh();
    runtime.render(&mut HostDom);
    RUNTIME.with_borrow_mut(|slot| *slot = Some(Box::new(runtime)));
}

/// For `run!`: the page's events answered, and the page made again.
#[doc(hidden)]
pub fn step<A: App>() {
    let events = crate::bek::host::dom::events();
    RUNTIME.with_borrow_mut(|slot| {
        let Some(runtime) = slot.as_mut().and_then(|any| any.downcast_mut::<Runtime<A>>()) else {
            return;
        };
        let mut changed = runtime.app.refresh();
        let language = crate::i18n::language();
        if language != runtime.language {
            runtime.language = language;
            changed = true;
        }
        for event in &events {
            let (target, current) = (event.target, event.current);
            if event.kind == LEFT && runtime.has_left(&mut HostDom, target) {
                continue;
            }
            let place = match event.kind.as_str() {
                "click" => Some(format!("{} {}", event.x, event.y)),
                "point" | "hold" | "finger" | "pinch" => {
                    Some(format!("{} {} {}", event.value, event.x, event.y))
                }
                _ => None,
            };
            let value = place.as_deref().unwrap_or(&event.value);
            changed |= runtime.answer(&event.kind, (target, current), value);
        }
        if changed {
            runtime.render(&mut HostDom);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::patch::tests::Recorded;

    /// A count, a button that adds one, and Back that sets it to zero while
    /// it is not.
    #[derive(Default)]
    struct Count(u32);

    #[derive(Clone)]
    enum Msg {
        Add,
        Zero,
    }

    impl App for Count {
        type Msg = Msg;

        fn view(&self) -> Node<Msg> {
            Node::new("x-page")
                .child(Node::new("b").text(self.0.to_string()))
                .child(Node::new("button").text("Add").on_tap(Msg::Add))
        }

        fn update(&mut self, message: Msg) {
            match message {
                Msg::Add => self.0 += 1,
                Msg::Zero => self.0 = 0,
            }
        }

        fn back(&self) -> Option<Msg> {
            (self.0 > 0).then_some(Msg::Zero)
        }
    }

    #[test]
    fn a_tap_makes_a_message_and_the_page_follows_the_state() {
        let (mut runtime, mut dom) = (Runtime::<Count>::new(), Recorded::default());
        runtime.render(&mut dom);
        assert!(dom.calls.contains(&"text #3 \"0\"".to_owned()));
        assert!(!runtime.answer("click", (3, 3), ""), "the count is not a button");
        assert!(runtime.answer("click", (4, 4), ""));
        dom.calls.clear();
        runtime.render(&mut dom);
        assert_eq!(dom.calls, ["text #3 \"1\"", "listen #1 back"]);
    }

    /// A row that opens when tapped, with a switch of its own in it.
    #[derive(Default)]
    struct Row {
        opened: bool,
        on: bool,
    }

    impl App for Row {
        type Msg = bool;

        fn view(&self) -> Node<bool> {
            let switch = Node::new("input").on("change", |value| value == "true");
            Node::new("x-row").on_tap(false).child(Node::new("b").text("Alarm")).child(switch)
        }

        fn update(&mut self, message: bool) {
            if message { self.on = true } else { self.opened = true }
        }
    }

    #[test]
    fn a_tap_on_a_control_in_a_row_is_the_controls_alone() {
        let (mut runtime, mut dom) = (Runtime::<Row>::new(), Recorded::default());
        // #2 the row, #3 its words, #4 the switch.
        runtime.render(&mut dom);
        assert!(!runtime.answer("click", (4, 2), ""), "the switch's tap is not the row's");
        assert!(runtime.answer("change", (4, 4), "true"));
        assert!(runtime.app.on && !runtime.app.opened);
        assert!(runtime.answer("click", (3, 2), ""), "a tap on the row's words is the row's");
        assert!(runtime.app.opened);
    }

    /// A list that opens a field to write in, which asks for the keyboard.
    #[derive(Default)]
    struct Writing(bool);

    impl App for Writing {
        type Msg = ();

        fn view(&self) -> Node<()> {
            let field = Node::new("x-field").child(Node::new("input")).focus();
            Node::new("x-page")
                .child(Node::new("button").on_tap(()))
                .child_if(self.0.then_some(field))
        }

        fn update(&mut self, (): ()) {
            self.0 = true;
        }
    }

    #[test]
    fn a_field_that_asks_is_given_the_keyboard_once_as_it_shows() {
        let (mut runtime, mut dom) = (Runtime::<Writing>::new(), Recorded::default());
        runtime.render(&mut dom);
        assert!(!dom.calls.iter().any(|call| call.starts_with("focus")));
        runtime.answer("click", (3, 3), "");
        runtime.render(&mut dom);
        // #4 the field's box, #5 its input.
        assert_eq!(dom.calls.iter().filter(|call| *call == "focus #5").count(), 1);
        dom.calls.clear();
        runtime.render(&mut dom);
        assert!(dom.calls.is_empty(), "not again while it stays: {:?}", dom.calls);
    }

    #[test]
    fn back_is_the_apps_while_it_takes_it() {
        let (mut runtime, mut dom) = (Runtime::<Count>::new(), Recorded::default());
        runtime.render(&mut dom);
        assert!(!runtime.answer("back", (1, 1), ""));
        runtime.answer("click", (4, 4), "");
        runtime.render(&mut dom);
        assert!(runtime.answer("back", (1, 1), ""));
        assert_eq!(runtime.app.0, 0);
        dom.calls.clear();
        runtime.render(&mut dom);
        assert!(dom.calls.contains(&"unlisten #1 back".to_owned()));
    }
}
