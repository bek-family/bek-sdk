//! What a person acts on: buttons, switches, sliders, fields, a search
//! bar, chips and tabs. Each says what it sends the app.

use super::layout::icon;
use super::node::Node;

/// How much a button stands out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    /// The page's main action.
    Filled,
    /// An action beside it.
    Tonal,
    Outlined,
    /// The least: words only.
    Text,
    /// What cannot be undone: something deleted, a number blocked.
    Critical,
    /// The way out beside it, on a sheet.
    Quiet,
}

impl Weight {
    fn class(self) -> &'static str {
        match self {
            Weight::Filled => "filled",
            Weight::Tonal => "tonal",
            Weight::Outlined => "outlined",
            Weight::Text => "text",
            Weight::Critical => "critical",
            Weight::Quiet => "quiet",
        }
    }
}

/// A button: its words and its weight; a tap sends a message.
#[must_use]
pub fn button<M: Clone + 'static>(words: impl Into<String>, weight: Weight, message: M) -> Node<M> {
    Node::new("button").class(weight.class()).text(words).on_tap(message)
}

/// A button with an icon before its words.
#[must_use]
pub fn iconed_button<M: Clone + 'static>(
    icon_name: &str,
    words: impl Into<String>,
    weight: Weight,
    message: M,
) -> Node<M> {
    Node::new("button")
        .class(weight.class())
        .class("iconed")
        .child(icon(icon_name))
        .child(Node::new("span").text(words))
        .on_tap(message)
}

/// A switch, on or off; `toggled` makes the message from where it is
/// turned.
#[must_use]
pub fn switch<M: 'static>(on: bool, toggled: impl Fn(bool) -> M + 'static) -> Node<M> {
    let node = Node::new("input").attr("type", "checkbox").attr("switch", "");
    let node = if on { node.attr("checked", "") } else { node };
    node.on("change", move |value| toggled(value == "true"))
}

/// A slider from `min` to `max` at `value`; `moved` makes the message from
/// where it is let go.
#[must_use]
pub fn slider<M: 'static>(
    value: f32,
    (min, max): (f32, f32),
    moved: impl Fn(f32) -> M + 'static,
) -> Node<M> {
    Node::new("input")
        .attr("type", "range")
        .attr("min", min.to_string())
        .attr("max", max.to_string())
        .attr("value", value.to_string())
        .on("change", move |given| moved(given.parse().unwrap_or(value)))
}

/// What a field takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Text,
    /// A phone number: the keyboard's dial pad.
    Phone,
    Number,
    Password,
}

/// A field with its label over it: what it holds now, and what it says
/// while empty; `typed` makes the message from its text as it changes.
#[must_use]
pub fn field<M: 'static>(
    label: impl Into<String>,
    (value, placeholder): (&str, &str),
    kind: FieldKind,
    typed: impl Fn(String) -> M + 'static,
) -> Node<M> {
    let kind = match kind {
        FieldKind::Text => "text",
        FieldKind::Phone => "tel",
        FieldKind::Number => "number",
        FieldKind::Password => "password",
    };
    let input = Node::new("input")
        .attr("type", kind)
        .attr("value", value)
        .attr("placeholder", placeholder)
        .on("input", move |text| typed(text.to_owned()));
    Node::new("x-field").child(Node::new("label").text(label)).child(input)
}

/// A search bar: its magnifier, its field, and, once something is typed,
/// the button that empties it.
#[must_use]
pub fn search<M: Clone + 'static>(
    (value, placeholder): (&str, &str),
    typed: impl Fn(String) -> M + 'static,
) -> Node<M> {
    let empty = typed(String::new());
    let input = Node::new("input")
        .attr("type", "text")
        .attr("value", value)
        .attr("placeholder", placeholder)
        .on("input", move |text| typed(text.to_owned()));
    let clear = (!value.is_empty()).then(|| icon("close").class("clear").on_tap(empty));
    Node::new("x-search").child(icon("search")).child(input).child_if(clear)
}

/// Chips side by side, wrapping.
#[must_use]
pub fn chips<M>(chips: impl IntoIterator<Item = Node<M>>) -> Node<M> {
    Node::new("x-chips").children(chips)
}

/// A chip: a choice or a filter, on when `selected`.
#[must_use]
pub fn chip<M: Clone + 'static>(words: impl Into<String>, selected: bool, message: M) -> Node<M> {
    let chip = Node::new("x-chip").class_if("selected", selected);
    chip.child(Node::new("span").text(words)).on_tap(message)
}

/// Tabs side by side: one of a few pages.
#[must_use]
pub fn tabs<M>(tabs: impl IntoIterator<Item = Node<M>>) -> Node<M> {
    Node::new("x-tabs").children(tabs)
}

/// A tab: the page shown when `selected`.
#[must_use]
pub fn tab<M: Clone + 'static>(words: impl Into<String>, selected: bool, message: M) -> Node<M> {
    Node::new("x-tab").class_if("selected", selected).text(words).on_tap(message)
}

/// How far something has come: a bar, `done` of it from 0 to 1.
#[must_use]
pub fn progress<M>(done: f32) -> Node<M> {
    let percent = (done.clamp(0.0, 1.0) * 100.0).round();
    Node::new("progress").attr("value", percent.to_string()).attr("max", "100")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_switch_says_where_it_is_turned() {
        let on: Node<bool> = switch(true, |on| on);
        assert!(on.attrs.iter().any(|(name, _)| name == "checked"));
        let (kind, make) = &on.handlers[0];
        assert_eq!((*kind, make("false")), ("change", false));
    }

    #[test]
    fn a_slider_says_where_it_is_let_go_and_keeps_its_value_on_nonsense() {
        let slider: Node<f32> = slider(40.0, (0.0, 100.0), |value| value);
        let make = &slider.handlers[0].1;
        assert!((make("75") - 75.0).abs() < f32::EPSILON);
        assert!((make("x") - 40.0).abs() < f32::EPSILON);
    }

    #[test]
    fn a_field_has_its_label_and_its_kind() {
        let field: Node<String> = field("Phone", ("", "+998"), FieldKind::Phone, |text| text);
        assert_eq!(field.children[0].text.as_deref(), Some("Phone"));
        assert!(field.children[1].attrs.contains(&("type".to_owned(), "tel".to_owned())));
    }
}
