//! A view in one place of a page an app wrote in markup: a page of rows
//! that are always there is its markup's, and what comes and goes on it, or
//! a page of its own, is made of widgets, and kept as the newest view says.

use super::dom::{Dom, HostDom, Id};
use super::node::Node;
use super::patch::{self, Handlers, LEFT, Mounted};

/// An element of the page that shows a view.
pub struct Place<M> {
    under: Id,
    view: Option<Mounted>,
    handlers: Handlers<M>,
    /// The field the keyboard was last given to, as the view asked.
    focused: Option<Id>,
}

impl<M> Place<M> {
    /// The element of that number, empty.
    #[must_use]
    pub fn new(element: u32) -> Self {
        Self { under: element, view: None, handlers: Handlers::new(), focused: None }
    }

    /// `view` shown, what is there changed only where it differs.
    pub fn show(&mut self, view: Node<M>) {
        self.show_on(&mut HostDom, view);
    }

    fn show_on(&mut self, dom: &mut impl Dom, view: Node<M>) {
        let mut handlers = Handlers::new();
        let shown = if let Some(old) = self.view.take() {
            patch::patch(dom, old, view, self.under, &mut handlers)
        } else {
            let mounted = patch::mount(dom, view, &mut handlers);
            dom.append(self.under, mounted.id);
            mounted
        };
        let wanted = shown.wanting_focus();
        if wanted != self.focused {
            if let Some(field) = wanted {
                dom.focus(field);
            }
            self.focused = wanted;
        }
        (self.view, self.handlers) = (Some(shown), handlers);
    }

    /// The message what a person did makes, when it is the view's: an event
    /// of `kind` on `target`, delivered to `current` with `value`, as the
    /// page's `events` have them; for a tap, `value` is where on it.
    #[must_use]
    pub fn hears(&self, kind: &str, (target, current): (u32, u32), value: &str) -> Option<M> {
        if kind == LEFT && self.view.as_ref()?.has_left(&mut HostDom, target) {
            return None;
        }
        let own = self.handlers.get(&current)?;
        if target != current && self.inside_another(target, current) {
            return None;
        }
        own.iter().find(|(own_kind, _)| *own_kind == kind).map(|(_, make)| make(value))
    }

    /// Whether `target`, under `current`, is in a control between them (or
    /// is one).
    fn inside_another(&self, target: Id, current: Id) -> bool {
        let Some(path) = self.view.as_ref().and_then(|view| view.path_to(target)) else {
            return false;
        };
        let under = path.iter().skip_while(|id| **id != current).skip(1);
        let its = |id: &Id| self.handlers.get(id).is_some_and(|its| patch::is_control(its));
        under.into_iter().any(its)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::patch::tests::Recorded;

    fn row(on: &str) -> Node<&'static str> {
        let switch = Node::new("input").attr("value", on).on("change", |_| "turned");
        Node::new("x-row").child(Node::new("b").text("Wi-Fi")).child(switch).on_tap("opened")
    }

    #[test]
    fn a_view_is_put_where_it_belongs_and_then_only_changed() {
        let (mut place, mut dom) = (Place::new(7), Recorded::default());
        place.show_on(&mut dom, row("off"));
        assert!(dom.calls.iter().any(|call| call == "append #2 to #7"), "{:?}", dom.calls);
        dom.calls.clear();
        place.show_on(&mut dom, row("on"));
        assert_eq!(dom.calls.len(), 1, "{:?}: its switch only", dom.calls);
    }

    #[test]
    fn a_tap_on_a_picture_only_watched_for_being_seen_is_the_rows() {
        let (mut place, mut dom) = (Place::new(7), Recorded::default());
        let picture = Node::new("img").on_sight(600.0, |_| "seen");
        place.show_on(&mut dom, Node::new("x-row").child(picture).on_tap("opened"));
        let view = place.view.as_ref().and_then(|view| view.path_to(3));
        assert_eq!(view.as_deref(), Some(&[2, 3][..]), "{:?}", dom.calls);
        assert_eq!(place.hears("click", (3, 2), ""), Some("opened"));
    }

    #[test]
    fn a_tap_on_a_rows_own_switch_is_not_the_rows() {
        let (mut place, mut dom) = (Place::new(7), Recorded::default());
        place.show_on(&mut dom, row("off"));
        let ids = place.view.as_ref().map(|view| (view.id, view.path_to(4)));
        let Some((row, Some(path))) = ids else { panic!("{:?}", dom.calls) };
        let switch = path[path.len() - 1];
        assert_eq!(place.hears("click", (row, row), ""), Some("opened"));
        assert_eq!(place.hears("click", (switch, row), ""), None);
        assert_eq!(place.hears("change", (switch, switch), "true"), Some("turned"));
        assert_eq!(place.hears("click", (99, 99), ""), None, "another's");
    }
}
