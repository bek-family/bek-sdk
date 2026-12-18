//! What stands over a page or at its edges: its bar with Back, a dialog, a
//! sheet, a snackbar, the floating button and the navigation bar.

use super::layout::icon;
use super::node::Node;

/// A page's bar: Back, if the page goes back, and its title.
#[must_use]
pub fn app_bar<M: Clone + 'static>(title: impl Into<String>, back: Option<M>) -> Node<M> {
    let bar = Node::new("x-app-bar");
    let bar = match back {
        Some(message) => bar.child(icon("chevron_left").on_tap(message)),
        None => bar,
    };
    bar.child(Node::new("span").text(title))
}

/// A dialog over the page: its title, what it says, and its buttons, at
/// its right foot.
#[must_use]
pub fn dialog<M>(
    title: impl Into<String>,
    text: impl Into<String>,
    buttons: impl IntoIterator<Item = Node<M>>,
) -> Node<M> {
    let card = Node::new("x-card")
        .child(Node::new("h2").text(title))
        .child(Node::new("p").text(text))
        .child(Node::new("x-actions").children(buttons));
    Node::new("x-dialog").child(card)
}

/// A sheet from the bottom of the page, its handle at its top.
#[must_use]
pub fn sheet<M>(children: impl IntoIterator<Item = Node<M>>) -> Node<M> {
    Node::new("x-sheet").child(Node::new("x-handle")).children(children)
}

/// A short message at the foot of the page, with an action if it has one.
#[must_use]
pub fn snackbar<M: Clone + 'static>(text: impl Into<String>, action: Option<(&str, M)>) -> Node<M> {
    let bar = Node::new("x-snackbar").child(Node::new("span").text(text));
    match action {
        Some((words, message)) => {
            bar.child(Node::new("button").class("text").text(words).on_tap(message))
        }
        None => bar,
    }
}

/// The page's main action, round, at its bottom right.
#[must_use]
pub fn fab<M: Clone + 'static>(icon_name: &str, message: M) -> Node<M> {
    Node::new("x-fab").child(icon(icon_name)).on_tap(message)
}

/// The app's own pages at its foot.
#[must_use]
pub fn nav_bar<M>(items: impl IntoIterator<Item = Node<M>>) -> Node<M> {
    Node::new("x-nav-bar").children(items)
}

/// A page of the navigation bar: its icon and its name; the one shown when
/// `selected`.
#[must_use]
pub fn nav_item<M: Clone + 'static>(
    icon_name: &str,
    words: impl Into<String>,
    selected: bool,
    message: M,
) -> Node<M> {
    Node::new("x-nav-item")
        .class_if("selected", selected)
        .child(icon(icon_name))
        .child(Node::new("span").text(words))
        .on_tap(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_with_back_takes_its_tap_on_the_arrow() {
        let bar: Node<u8> = app_bar("Settings", Some(3));
        assert_eq!(bar.children[0].text.as_deref(), Some("chevron_left"));
        assert_eq!((bar.children[0].handlers[0].1)(""), 3);
        let without: Node<u8> = app_bar("Settings", None);
        assert_eq!(without.children.len(), 1);
    }

    #[test]
    fn a_dialog_holds_its_card() {
        let dialog: Node<()> = dialog("Delete?", "It goes.", []);
        assert_eq!(dialog.children[0].tag, "x-card");
        assert_eq!(dialog.children[0].children.len(), 3);
    }
}
