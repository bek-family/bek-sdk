//! bek-host's `dom`: the app's element tree, which it builds and edits and
//! the system lays out and draws, and the events that happen on it.
//!
//! The tree is bounded as a whole (`dom::Limit`); an app that goes past a
//! bound is stopped with a sentence saying which. A number that is not a
//! node, or a node put inside itself, is ignored, as bek-host does.
//!
//! What an app sets as it is already changes nothing: an app may write its
//! whole page at each update, and the page is laid out and drawn again only
//! when some of it is new.

use page::dom::{self as tree, Document, Element, Kind, Node, NodeId};

use crate::bindings::bek::host::dom::{Event, Host, Rect};
use crate::state::AppState;

impl AppState {
    /// A tree edit's result, or the app stopped for the bound it passed.
    fn within<T>(result: Result<T, tree::Limit>) -> wasmtime::Result<T> {
        result.map_err(|limit| wasmtime::format_err!("{}", limit.sentence()))
    }
}

impl Host for AppState {
    fn root(&mut self) -> wasmtime::Result<NodeId> {
        Ok(tree::ROOT)
    }

    fn create_element(&mut self, tag: String) -> wasmtime::Result<NodeId> {
        Self::within(self.document.create_element(&tag))
    }

    fn create_text(&mut self, text: String) -> wasmtime::Result<NodeId> {
        Self::within(self.document.create_text(&text))
    }

    fn append_child(&mut self, parent: NodeId, child: NodeId) -> wasmtime::Result<()> {
        Self::within(self.document.append_child(parent, child))
    }

    fn insert_before(
        &mut self,
        parent: NodeId,
        child: NodeId,
        before: NodeId,
    ) -> wasmtime::Result<()> {
        Self::within(self.document.insert_before(parent, child, Some(before)))
    }

    fn remove(&mut self, child: NodeId) -> wasmtime::Result<()> {
        self.document.remove(child);
        Ok(())
    }

    fn release(&mut self, item: NodeId) -> wasmtime::Result<()> {
        self.document.release(item);
        Ok(())
    }

    fn set_text(&mut self, item: NodeId, text: String) -> wasmtime::Result<()> {
        if says(&self.document, item, &text) {
            return Ok(());
        }
        Self::within(self.document.set_text(item, &text))
    }

    fn set_attribute(&mut self, item: NodeId, name: String, value: String) -> wasmtime::Result<()> {
        if element(&self.document, item).is_some_and(|it| has(it, &name, &value)) {
            return Ok(());
        }
        Self::within(self.document.set_attribute(item, &name, &value))
    }

    fn remove_attribute(&mut self, item: NodeId, name: String) -> wasmtime::Result<()> {
        if element(&self.document, item).is_some_and(|it| lacks(it, &name)) {
            return Ok(());
        }
        Self::within(self.document.remove_attribute(item, &name))
    }

    fn get_attribute(&mut self, item: NodeId, name: String) -> wasmtime::Result<Option<String>> {
        Ok(self.document.get_attribute(item, &name))
    }

    fn toggle_class(&mut self, item: NodeId, name: String, on: bool) -> wasmtime::Result<()> {
        Self::within(self.document.toggle_class(item, &name, on))
    }

    fn set_style(&mut self, item: NodeId, property: String, value: String) -> wasmtime::Result<()> {
        if element(&self.document, item).is_some_and(|it| is_styled(it, &property, &value)) {
            return Ok(());
        }
        Self::within(self.document.set_style(item, &property, &value))
    }

    fn set_markup(&mut self, item: NodeId, markup: String) -> wasmtime::Result<Result<(), String>> {
        Self::within(self.document.set_markup(item, &markup))
    }

    fn query_all(&mut self, scope: NodeId, selector: String) -> wasmtime::Result<Vec<NodeId>> {
        Ok(self.document.query_all(scope, &selector))
    }

    fn parent(&mut self, item: NodeId) -> wasmtime::Result<Option<NodeId>> {
        Ok(self.document.parent(item))
    }

    fn children(&mut self, item: NodeId) -> wasmtime::Result<Vec<NodeId>> {
        Ok(self.document.children(item))
    }

    fn value(&mut self, item: NodeId) -> wasmtime::Result<String> {
        Ok(self.document.value(item))
    }

    fn focus(&mut self, item: NodeId) -> wasmtime::Result<()> {
        self.document.focus(item);
        Ok(())
    }

    fn bounds(&mut self, item: NodeId) -> wasmtime::Result<Option<Rect>> {
        let rect = self.document.last_layout().and_then(|layout| layout.rect_of(item));
        Ok(rect.map(|rect| Rect { x: rect.x, y: rect.y, width: rect.w, height: rect.h }))
    }

    /// What could not be read goes to the app's log, as a browser's console
    /// would have it.
    fn add_stylesheet(&mut self, css: String) -> wasmtime::Result<u32> {
        let (sheet, warnings) = Self::within(self.document.add_stylesheet(&css))?;
        self.requests.logs.extend(warnings.into_iter().map(|warning| format!("css: {warning}")));
        Ok(sheet)
    }

    fn remove_stylesheet(&mut self, sheet: u32) -> wasmtime::Result<()> {
        self.document.remove_stylesheet(sheet);
        Ok(())
    }

    fn listen(&mut self, item: NodeId, kind: String) -> wasmtime::Result<()> {
        Self::within(self.document.listen(item, &kind))
    }

    fn unlisten(&mut self, item: NodeId, kind: String) -> wasmtime::Result<()> {
        Self::within(self.document.unlisten(item, &kind))
    }

    fn events(&mut self) -> wasmtime::Result<Vec<Event>> {
        let events = self.document.take_events().into_iter().map(|event| Event {
            kind: event.kind,
            target: event.target,
            current: event.current,
            value: event.value,
            x: event.x,
            y: event.y,
        });
        Ok(events.collect())
    }
}

fn element(document: &Document, item: NodeId) -> Option<&Element> {
    document.node(item).and_then(Node::element)
}

/// Whether `item` holds `text` and nothing else.
fn says(document: &Document, item: NodeId, text: &str) -> bool {
    let Some(node) = document.node(item) else {
        return false;
    };
    match (&node.kind, node.children.as_slice()) {
        (Kind::Text(said), _) => said == text,
        (Kind::Element(_), []) => text.is_empty(),
        (Kind::Element(_), [only]) => {
            let only = document.node(*only).map(|node| &node.kind);
            !text.is_empty() && matches!(only, Some(Kind::Text(said)) if said == text)
        }
        (Kind::Element(_), _) => false,
    }
}

/// Whether `element`'s attribute `name` is `value`, and a control still is
/// as that made it: what the person typed or ticked since is set again.
fn has(element: &Element, name: &str, value: &str) -> bool {
    let name = name.trim().to_ascii_lowercase();
    let left = match name.as_str() {
        "value" => element.value == value,
        "checked" => element.checked && value.is_empty(),
        _ => true,
    };
    left && element.attr(&name) == Some(value)
}

/// Whether `element` has no attribute `name`, nor what one would have left.
fn lacks(element: &Element, name: &str) -> bool {
    let name = name.trim().to_ascii_lowercase();
    let left = match name.as_str() {
        "value" => element.value.is_empty(),
        "checked" => !element.checked,
        "style" => element.style.is_empty(),
        _ => true,
    };
    left && element.attr(&name).is_none()
}

/// Whether `element`'s own style says `value` for `property`, or nothing
/// of it when that is empty.
fn is_styled(element: &Element, property: &str, value: &str) -> bool {
    let (property, value) = (property.trim().to_ascii_lowercase(), value.trim());
    let said = element.style.iter().find(|(name, _)| *name == property);
    said.map_or("", |(_, said)| said.as_str()) == value
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page of a line of text and a switch.
    fn page() -> (Document, NodeId, NodeId) {
        let mut document = Document::default();
        let markup = "<p class=\"a\" style=\"color: red\">Off</p><input type=\"checkbox\"/>";
        document.set_markup(tree::ROOT, markup).unwrap().unwrap();
        let children = document.children(tree::ROOT);
        (document, children[0], children[1])
    }

    #[test]
    fn what_is_so_already_is_known() {
        let (mut document, line, switch) = page();
        assert!(says(&document, line, "Off") && !says(&document, line, "On"));
        assert!(says(&document, switch, "") && !says(&document, line, ""));
        assert!(!says(&document, tree::ROOT, "Off"), "it holds more than text");
        assert!(!says(&document, 9999, ""), "no such node");
        document.set_style(line, "Width", " 3px ").unwrap();
        let line = element(&document, line).unwrap();
        assert!(has(line, "Class", "a") && !has(line, "class", "b") && lacks(line, "id"));
        assert!(is_styled(line, "width", "3px") && is_styled(line, "color", "red"));
        assert!(is_styled(line, "height", "") && !is_styled(line, "width", ""));
    }

    #[test]
    fn a_control_the_person_changed_is_set_again() {
        let (mut document, _, switch) = page();
        document.set_attribute(switch, "checked", "").unwrap();
        assert!(has(element(&document, switch).unwrap(), "checked", ""));
        document.click(switch, 0.0, 0.0);
        let turned = element(&document, switch).unwrap();
        assert!(!turned.checked, "turned off by a tap");
        assert!(!has(turned, "checked", "") && !lacks(turned, "checked"));
    }
}
