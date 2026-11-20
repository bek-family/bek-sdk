//! The page kept as the newest description says: a node new to it made,
//! one gone released, one kept changed only where it differs. Children are
//! matched by their places.

use std::collections::HashMap;

use super::dom::{Dom, Id};
use super::node::{Handler, Node};

/// A node as it is on the page.
pub(crate) struct Mounted {
    pub id: Id,
    tag: &'static str,
    attrs: Vec<(String, String)>,
    text: Option<String>,
    /// The events listened for on it.
    kinds: Vec<&'static str>,
    children: Vec<Mounted>,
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
    Mounted { id, tag: node.tag, attrs: node.attrs, text: node.text, kinds, children }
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
    Mounted { id, tag: new.tag, attrs: new.attrs, text: new.text, kinds, children }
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

/// The children matched by their places: each kept one changed, a new one
/// made at the end, one no longer there released.
fn patch_children<M>(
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
