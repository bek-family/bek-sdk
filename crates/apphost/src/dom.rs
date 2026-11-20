//! bek-host's `dom`: the app's element tree, which it builds and edits and
//! the system lays out and draws, and the events that happen on it.
//!
//! The tree is bounded as a whole (`dom::Limit`); an app that goes past a
//! bound is stopped with a sentence saying which. A number that is not a
//! node, or a node put inside itself, is ignored, as bek-host does.

use page::dom::{self as tree, NodeId};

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
        Self::within(self.document.set_text(item, &text))
    }

    fn set_attribute(&mut self, item: NodeId, name: String, value: String) -> wasmtime::Result<()> {
        Self::within(self.document.set_attribute(item, &name, &value))
    }

    fn remove_attribute(&mut self, item: NodeId, name: String) -> wasmtime::Result<()> {
        Self::within(self.document.remove_attribute(item, &name))
    }

    fn get_attribute(&mut self, item: NodeId, name: String) -> wasmtime::Result<Option<String>> {
        Ok(self.document.get_attribute(item, &name))
    }

    fn toggle_class(&mut self, item: NodeId, name: String, on: bool) -> wasmtime::Result<()> {
        Self::within(self.document.toggle_class(item, &name, on))
    }

    fn set_style(&mut self, item: NodeId, property: String, value: String) -> wasmtime::Result<()> {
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
