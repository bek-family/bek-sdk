//! What the runtime does to the page, as a trait: the host's element tree
//! through the `dom` interface, or a record of the calls for a test.

/// An element's number on the page.
pub type Id = u32;

/// The calls the runtime makes on the page.
pub trait Dom {
    fn root(&mut self) -> Id;
    fn create(&mut self, tag: &str) -> Id;
    fn set_text(&mut self, node: Id, text: &str);
    fn set_attribute(&mut self, node: Id, name: &str, value: &str);
    fn remove_attribute(&mut self, node: Id, name: &str);
    fn append(&mut self, parent: Id, child: Id);
    fn insert_before(&mut self, parent: Id, child: Id, before: Id);
    /// Out of the page and forgotten, with everything under it.
    fn release(&mut self, node: Id);
    fn listen(&mut self, node: Id, kind: &str);
    fn unlisten(&mut self, node: Id, kind: &str);
    /// The keyboard given to a field.
    fn focus(&mut self, node: Id);
}

/// The host's element tree, through the phone's world.
pub struct HostDom;

impl Dom for HostDom {
    fn root(&mut self) -> Id {
        crate::bek::host::dom::root()
    }

    fn create(&mut self, tag: &str) -> Id {
        crate::bek::host::dom::create_element(tag)
    }

    fn set_text(&mut self, node: Id, text: &str) {
        crate::bek::host::dom::set_text(node, text);
    }

    fn set_attribute(&mut self, node: Id, name: &str, value: &str) {
        crate::bek::host::dom::set_attribute(node, name, value);
    }

    fn remove_attribute(&mut self, node: Id, name: &str) {
        crate::bek::host::dom::remove_attribute(node, name);
    }

    fn append(&mut self, parent: Id, child: Id) {
        crate::bek::host::dom::append_child(parent, child);
    }

    fn insert_before(&mut self, parent: Id, child: Id, before: Id) {
        crate::bek::host::dom::insert_before(parent, child, before);
    }

    fn release(&mut self, node: Id) {
        crate::bek::host::dom::release(node);
    }

    fn listen(&mut self, node: Id, kind: &str) {
        crate::bek::host::dom::listen(node, kind);
    }

    fn unlisten(&mut self, node: Id, kind: &str) {
        crate::bek::host::dom::unlisten(node, kind);
    }

    fn focus(&mut self, node: Id) {
        crate::bek::host::dom::focus(node);
    }
}
