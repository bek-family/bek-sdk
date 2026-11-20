//! The page's nodes as the inspector shows them: each one's place in the
//! tree, what it is, its box on the screen by the last layout, and its
//! computed style.

use page::Viewport;
use page::dom::layout::{Layout, Rect};
use page::dom::style::{self, Style};
use page::dom::{Document, Element, Kind, NodeId, paint};
use serde::Serialize;

/// The most of a text node the inspector shows.
const MAX_TEXT: usize = 200;

/// One node of the page.
#[derive(Debug, Serialize)]
pub struct Node {
    pub id: NodeId,
    pub depth: usize,
    #[serde(flatten)]
    pub what: What,
    /// Its box on the screen, `[x, y, width, height]`, scrolled as it is
    /// shown; none before a layout, or for a node not laid out.
    pub rect: Option<[f32; 4]>,
    /// Its computed style, where it is not the initial one or inherited:
    /// `display: flex; gap: 16px`.
    pub style: String,
}

/// What a node is.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum What {
    Element {
        tag: String,
        /// Its attributes but its classes, which are apart.
        attributes: Vec<(String, String)>,
        classes: Vec<String>,
        /// The events the app listens for on it.
        listeners: Vec<String>,
        /// A field's or a select's value; a toggle's state.
        value: Option<String>,
        focused: bool,
    },
    Text {
        text: String,
    },
}

/// Every node of the page, in document order.
pub fn nodes(document: &mut Document, viewport: Viewport) -> Vec<Node> {
    document.styles(&viewport.env());
    let document = &*document;
    let layout = document.last_layout();
    let initial = Style::initial();
    document
        .walk()
        .into_iter()
        .filter_map(|(id, depth)| {
            let node = document.node(id)?;
            let rect = layout.and_then(|layout| on_screen(document, layout, id, viewport));
            let style = match node.element() {
                Some(element) => described(document, id, element, &initial),
                None => String::new(),
            };
            Some(Node { id, depth, what: what(document, id, &node.kind), rect, style })
        })
        .collect()
}

/// The page as text, a node a line, with each one's box and style: what a
/// terminal or a test reads.
pub fn outline(document: &mut Document, viewport: Viewport) -> String {
    let mut text = document.outline_with(&viewport.env(), true, true).join("\n");
    text.push('\n');
    text
}

fn what(document: &Document, id: NodeId, kind: &Kind) -> What {
    match kind {
        Kind::Text(text) => What::Text { text: text.chars().take(MAX_TEXT).collect() },
        Kind::Element(element) => What::Element {
            tag: element.tag.clone(),
            attributes: element.attrs.iter().filter(|(name, _)| name != "class").cloned().collect(),
            classes: element.classes.clone(),
            listeners: element.listeners.clone(),
            value: value_of(element),
            focused: document.focused == Some(id),
        },
    }
}

fn value_of(element: &Element) -> Option<String> {
    if element.is_toggle() {
        return Some(if element.checked { "on" } else { "off" }.to_owned());
    }
    (element.is_field() || element.is_select()).then(|| element.value.clone())
}

fn described(document: &Document, id: NodeId, element: &Element, initial: &Style) -> String {
    let Some(computed) = document.computed(id) else {
        return String::new();
    };
    let parent = document.parent(id).and_then(|parent| document.computed(parent));
    style::describe(computed, parent.unwrap_or(initial), &element.tag)
}

/// A node's box where it is shown: moved by every container around it
/// that is scrolled, as far as that one can scroll.
fn on_screen(
    document: &Document,
    layout: &Layout,
    id: NodeId,
    viewport: Viewport,
) -> Option<[f32; 4]> {
    let Rect { x, y, w, h } = layout.rect_of(id)?;
    let (mut left, mut top) = (viewport.rect.x + x, viewport.rect.y + y);
    let mut around = document.parent(id);
    while let Some(container) = around {
        if let Some(&(sx, sy)) = document.scroll.get(&container) {
            let (most_x, most_y) = paint::max_scroll(layout, container);
            left -= sx.clamp(0.0, most_x);
            top -= sy.clamp(0.0, most_y);
        }
        around = document.parent(container);
    }
    Some([left, top, w, h])
}

#[cfg(test)]
mod tests {
    use super::*;
    use page::Images;
    use render::{Canvas, Fonts};

    fn shown(markup: &str, sheet: &str) -> (Document, Viewport) {
        let mut document = Document::new();
        document.set_markup(page::dom::ROOT, markup).unwrap().unwrap();
        document.add_stylesheet(sheet).unwrap();
        let viewport = Viewport { rect: render::Rect::new(0.0, 0.0, 200.0, 300.0), dark: false };
        let mut canvas = Canvas::new(200, 300);
        page::draw(&mut document, viewport, &mut canvas, &mut Fonts::new(), &Images::default());
        (document, viewport)
    }

    #[test]
    fn each_element_has_its_tag_its_box_and_its_style() {
        let (mut document, viewport) = shown(
            "<div id='box' class='red'>Hi</div>",
            "body { margin: 0; } .red { height: 40px; }",
        );
        let nodes = nodes(&mut document, viewport);
        let div = nodes
            .iter()
            .find(|node| matches!(&node.what, What::Element { tag, .. } if tag == "div"));
        let div = div.expect("the div");
        assert_eq!(div.rect, Some([0.0, 0.0, 200.0, 40.0]));
        assert!(div.style.contains("height: 40px"), "{}", div.style);
        let What::Element { attributes, classes, .. } = &div.what else { unreachable!() };
        assert_eq!(attributes, &[("id".to_owned(), "box".to_owned())]);
        assert_eq!(classes, &["red".to_owned()]);
        assert!(nodes.iter().any(|node| matches!(&node.what, What::Text { text } if text == "Hi")));
    }

    #[test]
    fn a_box_in_a_scrolled_container_moves_with_it() {
        let sheet = "body { margin: 0; } #list { height: 100px; overflow-y: scroll; } \
                     .row { height: 60px; }";
        let markup =
            "<div id='list'><div class='row'></div><div id='second' class='row'></div></div>";
        let (mut document, viewport) = shown(markup, sheet);
        assert!(document.scroll_at(10.0, 10.0, 0.0, 15.0));
        let second = document.element_by_id("second").unwrap();
        let nodes = nodes(&mut document, viewport);
        let node = nodes.iter().find(|node| node.id == second).unwrap();
        assert_eq!(node.rect, Some([0.0, 45.0, 200.0, 60.0]));
    }
}
