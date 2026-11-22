//! The page kept as the newest description says: a node new to it made,
//! one gone released, one kept changed only where it differs. Children are
//! matched by their keys when they have them, wherever they moved, and
//! else by their places.

use std::collections::{HashMap, VecDeque};

use super::dom::{Dom, Id};
use super::node::{Handler, Node};

/// A node as it is on the page.
pub(crate) struct Mounted {
    pub id: Id,
    key: Option<String>,
    focus: bool,
    tag: &'static str,
    attrs: Vec<(String, String)>,
    text: Option<String>,
    /// The events listened for on it.
    kinds: Vec<&'static str>,
    children: Vec<Mounted>,
}

impl Mounted {
    /// The field the keyboard is to be given to: the first one in the first
    /// element that asks for it (or that element itself).
    pub(crate) fn wanting_focus(&self) -> Option<Id> {
        if self.focus {
            return Some(self.first_field().unwrap_or(self.id));
        }
        self.children.iter().find_map(Mounted::wanting_focus)
    }

    fn first_field(&self) -> Option<Id> {
        if matches!(self.tag, "input" | "textarea") {
            return Some(self.id);
        }
        self.children.iter().find_map(Mounted::first_field)
    }

    /// The elements from this one down to `target`, both counted; none
    /// when `target` is not under it.
    pub(crate) fn path_to(&self, target: Id) -> Option<Vec<Id>> {
        if self.id == target {
            return Some(vec![self.id]);
        }
        self.children.iter().find_map(|child| {
            let mut path = child.path_to(target)?;
            path.insert(0, self.id);
            Some(path)
        })
    }
}

/// What makes each element's messages, by its number.
pub(crate) type Handlers<M> = HashMap<Id, Vec<(&'static str, Handler<M>)>>;

/// `node` made on the page, with all under it; its handlers kept.
pub(crate) fn mount<M>(dom: &mut impl Dom, node: Node<M>, handlers: &mut Handlers<M>) -> Mounted {
    let id = dom.create(node.tag);
    for (name, value) in &node.attrs {
        dom.set_attribute(id, name, value);
    }
    if let Some(text) = &node.text {
        dom.set_text(id, text);
    }
    let kinds = listen(dom, id, &node.handlers, &[]);
    keep(handlers, id, node.handlers);
    let children = node
        .children
        .into_iter()
        .map(|child| {
            let mounted = mount(dom, child, handlers);
            dom.append(id, mounted.id);
            mounted
        })
        .collect();
    Mounted {
        id,
        key: node.key,
        focus: node.focus,
        tag: node.tag,
        attrs: node.attrs,
        text: node.text,
        kinds,
        children,
    }
}

/// `old`, a child of `parent`, made as `new` says: changed where they
/// differ, or made again when they are not the same kind of node.
pub(crate) fn patch<M>(
    dom: &mut impl Dom,
    old: Mounted,
    new: Node<M>,
    parent: Id,
    handlers: &mut Handlers<M>,
) -> Mounted {
    // Another element, or text where children were: made again.
    if old.tag != new.tag || old.text.is_some() != new.text.is_some() {
        let mounted = mount(dom, new, handlers);
        dom.insert_before(parent, mounted.id, old.id);
        dom.release(old.id);
        return mounted;
    }
    let id = old.id;
    patch_attributes(dom, id, &old.attrs, &new.attrs);
    if let Some(text) = new.text.as_ref().filter(|text| old.text.as_ref() != Some(*text)) {
        dom.set_text(id, text);
    }
    let kinds = listen(dom, id, &new.handlers, &old.kinds);
    keep(handlers, id, new.handlers);
    let children = patch_children(dom, id, old.children, new.children, handlers);
    let (key, focus, tag, attrs, text) = (new.key, new.focus, new.tag, new.attrs, new.text);
    Mounted { id, key, focus, tag, attrs, text, kinds, children }
}

fn patch_attributes(
    dom: &mut impl Dom,
    id: Id,
    old: &[(String, String)],
    new: &[(String, String)],
) {
    for (name, value) in new {
        if !old.iter().any(|(was, before)| was == name && before == value) {
            dom.set_attribute(id, name, value);
        }
    }
    for (name, _) in old {
        if !new.iter().any(|(is, _)| is == name) {
            dom.remove_attribute(id, name);
        }
    }
}

/// The children made as `new` says: by their keys, if any has one, else
/// by their places.
fn patch_children<M>(
    dom: &mut impl Dom,
    id: Id,
    old: Vec<Mounted>,
    new: Vec<Node<M>>,
    handlers: &mut Handlers<M>,
) -> Vec<Mounted> {
    if old.iter().any(|child| child.key.is_some()) || new.iter().any(|child| child.key.is_some()) {
        return by_keys(dom, id, old, new, handlers);
    }
    by_places(dom, id, old, new, handlers)
}

/// The children matched by their places: each kept one changed, a new one
/// made at the end, one no longer there released.
fn by_places<M>(
    dom: &mut impl Dom,
    id: Id,
    old: Vec<Mounted>,
    new: Vec<Node<M>>,
    handlers: &mut Handlers<M>,
) -> Vec<Mounted> {
    let mut old = old.into_iter();
    let mut children = Vec::with_capacity(new.len());
    for child in new {
        let mounted = if let Some(was) = old.next() {
            patch(dom, was, child, id, handlers)
        } else {
            let mounted = mount(dom, child, handlers);
            dom.append(id, mounted.id);
            mounted
        };
        children.push(mounted);
    }
    for gone in old {
        dom.release(gone.id);
    }
    children
}

/// The children matched by their keys, wherever they were, those without
/// one by their places among those without: each kept one changed and,
/// if it is out of its place, moved; a new one made in its place; one no
/// longer there released.
fn by_keys<M>(
    dom: &mut impl Dom,
    id: Id,
    old: Vec<Mounted>,
    new: Vec<Node<M>>,
    handlers: &mut Handlers<M>,
) -> Vec<Mounted> {
    let mut order: Vec<Id> = old.iter().map(|child| child.id).collect();
    let (mut keyed, mut placed) = (HashMap::new(), VecDeque::new());
    for child in old {
        match child.key.clone() {
            Some(key) => _ = keyed.insert(key, child),
            None => placed.push_back(child),
        }
    }
    let pairs: Vec<(Option<Mounted>, Node<M>)> = new
        .into_iter()
        .map(|child| match &child.key {
            Some(key) => (keyed.remove(key), child),
            None => (placed.pop_front(), child),
        })
        .collect();
    for gone in keyed.into_values().chain(placed) {
        order.retain(|kept| *kept != gone.id);
        dom.release(gone.id);
    }
    let mut children = Vec::with_capacity(pairs.len());
    for (at, (was, child)) in pairs.into_iter().enumerate() {
        let mounted = match was {
            Some(was) => {
                let before = was.id;
                let mounted = patch(dom, was, child, id, handlers);
                order
                    .iter_mut()
                    .filter(|kept| **kept == before)
                    .for_each(|kept| *kept = mounted.id);
                mounted
            }
            None => mount(dom, child, handlers),
        };
        put_at(dom, id, &mut order, at, mounted.id);
        children.push(mounted);
    }
    children
}

/// `child` put as `parent`'s child number `at`, `order` being its children
/// as they are on the page: moved, or put in, only if it is not there.
fn put_at(dom: &mut impl Dom, parent: Id, order: &mut Vec<Id>, at: usize, child: Id) {
    if order.get(at) == Some(&child) {
        return;
    }
    if let Some(was) = order.iter().position(|kept| *kept == child) {
        order.remove(was);
    }
    match order.get(at) {
        Some(&before) => dom.insert_before(parent, child, before),
        None => dom.append(parent, child),
    }
    order.insert(at.min(order.len()), child);
}

/// The events `handlers` want heard on `id` listened for, those only `was`
/// wanted no longer; the kinds listened for now.
fn listen<M>(
    dom: &mut impl Dom,
    id: Id,
    handlers: &[(&'static str, Handler<M>)],
    was: &[&'static str],
) -> Vec<&'static str> {
    let mut kinds: Vec<&'static str> = handlers.iter().map(|(kind, _)| *kind).collect();
    kinds.dedup();
    for kind in kinds.iter().filter(|kind| !was.contains(kind)) {
        dom.listen(id, kind);
    }
    for kind in was.iter().filter(|kind| !kinds.contains(kind)) {
        dom.unlisten(id, kind);
    }
    kinds
}

fn keep<M>(handlers: &mut Handlers<M>, id: Id, own: Vec<(&'static str, Handler<M>)>) {
    if !own.is_empty() {
        handlers.insert(id, own);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A page in memory: each call recorded, elements numbered from 2 (1 is
    /// the root).
    #[derive(Default)]
    pub struct Recorded {
        pub calls: Vec<String>,
        next: Id,
    }

    impl Dom for Recorded {
        fn root(&mut self) -> Id {
            1
        }
        fn create(&mut self, tag: &str) -> Id {
            self.next = self.next.max(1) + 1;
            self.calls.push(format!("create {tag} #{}", self.next));
            self.next
        }
        fn set_text(&mut self, node: Id, text: &str) {
            self.calls.push(format!("text #{node} {text:?}"));
        }
        fn set_attribute(&mut self, node: Id, name: &str, value: &str) {
            self.calls.push(format!("set #{node} {name}={value:?}"));
        }
        fn remove_attribute(&mut self, node: Id, name: &str) {
            self.calls.push(format!("unset #{node} {name}"));
        }
        fn append(&mut self, parent: Id, child: Id) {
            self.calls.push(format!("append #{child} to #{parent}"));
        }
        fn insert_before(&mut self, parent: Id, child: Id, before: Id) {
            self.calls.push(format!("insert #{child} before #{before} in #{parent}"));
        }
        fn release(&mut self, node: Id) {
            self.calls.push(format!("release #{node}"));
        }
        fn listen(&mut self, node: Id, kind: &str) {
            self.calls.push(format!("listen #{node} {kind}"));
        }
        fn unlisten(&mut self, node: Id, kind: &str) {
            self.calls.push(format!("unlisten #{node} {kind}"));
        }
        fn focus(&mut self, node: Id) {
            self.calls.push(format!("focus #{node}"));
        }
    }

    fn list(items: &[&str]) -> Node<()> {
        Node::new("x-section").children(items.iter().map(|item| Node::new("x-row").text(*item)))
    }

    #[test]
    fn a_node_is_made_with_its_attributes_text_children_and_listeners() {
        let (mut dom, mut handlers) = (Recorded::default(), Handlers::new());
        let node: Node<()> =
            Node::new("x-row").class("link").on_tap(()).child(Node::new("b").text("Wi-Fi"));
        let mounted = mount(&mut dom, node, &mut handlers);
        assert_eq!(
            dom.calls,
            [
                "create x-row #2",
                "set #2 class=\"link\"",
                "listen #2 click",
                "create b #3",
                "text #3 \"Wi-Fi\"",
                "append #3 to #2",
            ]
        );
        assert!(handlers.contains_key(&mounted.id));
    }

    #[test]
    fn only_what_changed_is_written_again() {
        let (mut dom, mut handlers) = (Recorded::default(), Handlers::new());
        let mounted = mount(&mut dom, list(&["One", "Two"]), &mut handlers);
        dom.calls.clear();
        let patched = patch(&mut dom, mounted, list(&["One", "Three", "Four"]), 1, &mut handlers);
        assert_eq!(
            dom.calls,
            ["text #4 \"Three\"", "create x-row #5", "text #5 \"Four\"", "append #5 to #2"]
        );
        dom.calls.clear();
        patch(&mut dom, patched, list(&["One"]), 1, &mut handlers);
        assert_eq!(dom.calls, ["release #4", "release #5"]);
    }

    /// A list of rows, each keyed by its words.
    fn keyed(items: &[&str]) -> Node<()> {
        let rows = items.iter().map(|item| Node::new("x-row").key(*item).text(*item));
        Node::new("x-section").children(rows)
    }

    #[test]
    fn keyed_children_are_kept_and_moved_rather_than_written_again() {
        let (mut dom, mut handlers) = (Recorded::default(), Handlers::new());
        // #3 A, #4 B, #5 C under #2.
        let mounted = mount(&mut dom, keyed(&["A", "B", "C"]), &mut handlers);
        dom.calls.clear();
        let patched = patch(&mut dom, mounted, keyed(&["New", "A", "C"]), 1, &mut handlers);
        assert_eq!(
            dom.calls,
            ["release #4", "create x-row #6", "text #6 \"New\"", "insert #6 before #3 in #2"],
            "B gone, New put first; A and C kept as they were"
        );
        dom.calls.clear();
        let patched = patch(&mut dom, patched, keyed(&["C", "New", "A"]), 1, &mut handlers);
        assert_eq!(dom.calls, ["insert #5 before #6 in #2"], "C moved, the rest in place");
        let ids: Vec<Id> = patched.children.iter().map(|child| child.id).collect();
        assert_eq!(ids, [5, 6, 3]);
    }

    #[test]
    fn another_kind_of_node_is_made_again_in_its_place() {
        let (mut dom, mut handlers) = (Recorded::default(), Handlers::new());
        let mounted = mount(&mut dom, Node::<()>::new("x-row").text("A"), &mut handlers);
        dom.calls.clear();
        patch(&mut dom, mounted, Node::new("x-card").text("A"), 1, &mut handlers);
        assert_eq!(
            dom.calls,
            ["create x-card #3", "text #3 \"A\"", "insert #3 before #2 in #1", "release #2"]
        );
    }

    #[test]
    fn attributes_and_listeners_follow_the_description() {
        let (mut dom, mut handlers) = (Recorded::default(), Handlers::new());
        let checked: Node<()> = Node::new("input").attr("checked", "").on("change", |_| ());
        let mounted = mount(&mut dom, checked, &mut handlers);
        dom.calls.clear();
        patch(&mut dom, mounted, Node::new("input"), 1, &mut handlers);
        assert_eq!(dom.calls, ["unset #2 checked", "unlisten #2 change"]);
    }
}
