//! A list's widgets: a row (Flutter's list tile), what goes at its start
//! (a tile, an avatar) and at its end (a value, a chevron, a badge, a
//! switch), and what a list shows when it has nothing.

use super::layout::{Tint, icon, tile};
use super::node::Node;
use super::parts::{Soft, soft_tile};

/// A row of a section, as Flutter's `ListTile`: what it is at its start,
/// its name and what it says under it, and its end.
pub struct ListTile<M> {
    title: String,
    subtitle: Option<String>,
    leading: Option<Node<M>>,
    trailing: Option<Node<M>>,
    tap: Option<M>,
}

impl<M: Clone + 'static> ListTile<M> {
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self { title: title.into(), subtitle: None, leading: None, trailing: None, tap: None }
    }

    /// What it says under its name.
    #[must_use]
    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    /// An icon on a colored tile at its start.
    #[must_use]
    pub fn icon(mut self, name: &str, tint: Tint) -> Self {
        self.leading = Some(tile(name, tint));
        self
    }

    /// An icon on a tile of one of the design's soft colours at its start.
    #[must_use]
    pub fn soft(self, name: &str, soft: Soft) -> Self {
        self.leading(soft_tile(name, soft))
    }

    /// Any widget at its start: an avatar, an image.
    #[must_use]
    pub fn leading(mut self, widget: impl Into<Node<M>>) -> Self {
        self.leading = Some(widget.into());
        self
    }

    /// Any widget at its end: a switch, a badge.
    #[must_use]
    pub fn trailing(mut self, widget: impl Into<Node<M>>) -> Self {
        self.trailing = Some(widget.into());
        self
    }

    /// A value at its end, muted.
    #[must_use]
    pub fn value(self, value: impl Into<String>) -> Self {
        self.trailing(Node::new("x-value").text(value))
    }

    /// What it is set to at its end, with the chevron that says a tap on it
    /// opens what changes it.
    #[must_use]
    pub fn opens(self, value: impl Into<String>, message: M) -> Self {
        let value = Node::new("x-value").text(value);
        self.trailing(Node::new("x-end").child(value).child(chevron())).on_tap(message)
    }

    /// A tap on it sends `message`; a chevron at its end says it opens
    /// something, unless something else is there.
    #[must_use]
    pub fn on_tap(mut self, message: M) -> Self {
        self.tap = Some(message);
        if self.trailing.is_none() {
            self.trailing = Some(chevron());
        }
        self
    }
}

impl<M: Clone + 'static> From<ListTile<M>> for Node<M> {
    fn from(tile: ListTile<M>) -> Self {
        let mut words = Node::new("x-text").child(Node::new("b").text(tile.title));
        if let Some(subtitle) = tile.subtitle {
            words = words.child(Node::new("small").text(subtitle));
        }
        let row = match tile.leading {
            Some(leading) => {
                let line = Node::new("x-line").child(words).child_if(tile.trailing);
                Node::new("x-row").class("led").child(leading).child(line)
            }
            None => Node::new("x-row").child(words).child_if(tile.trailing),
        };
        match tile.tap {
            Some(message) => row.class("link").on_tap(message),
            None => row,
        }
    }
}

/// What says that something opens.
fn chevron<M>() -> Node<M> {
    icon("chevron_right").class("chevron")
}

/// A row that chooses one of a few, marked when it is the one `chosen`.
#[must_use]
pub fn option<M: Clone + 'static>(name: impl Into<String>, chosen: bool, message: M) -> Node<M> {
    let mark = if chosen { icon("check").class("chosen") } else { Node::new("span") };
    ListTile::new(name).trailing(mark).on_tap(message).into()
}

/// Whether something is done, as a box at the start of its row says.
#[must_use]
pub fn check<M>(done: bool) -> Node<M> {
    let mark = done.then(|| icon("check"));
    Node::new("x-check").class_if("on", done).child_if(mark)
}

/// A person or a thing, round: their initials on a color.
#[must_use]
pub fn avatar<M>(initials: &str, tint: Tint) -> Node<M> {
    Node::new("x-avatar").var("--tint", tint.token()).text(initials)
}

/// A count on something: red, small.
#[must_use]
pub fn badge<M>(count: impl Into<String>) -> Node<M> {
    Node::new("x-badge").text(count)
}

/// Nothing to show yet: a large icon, what it is, and what to do.
#[must_use]
pub fn empty<M>(icon_name: &str, title: impl Into<String>, text: impl Into<String>) -> Node<M> {
    Node::new("x-empty")
        .child(icon(icon_name))
        .child(Node::new("b").text(title))
        .child(Node::new("span").text(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tile_that_opens_something_has_a_chevron_and_takes_taps() {
        let row: Node<u8> =
            ListTile::new("Wi-Fi").subtitle("Home").icon("wifi", Tint::Blue).on_tap(7).into();
        assert_eq!(row.tag, "x-row");
        assert_eq!(
            row.children.iter().map(|child| child.tag).collect::<Vec<_>>(),
            ["x-tile", "x-line"]
        );
        let line = &row.children[1];
        assert_eq!(
            line.children.iter().map(|child| child.tag).collect::<Vec<_>>(),
            ["x-text", "x-icon"]
        );
        assert_eq!(row.handlers.len(), 1);
        assert_eq!((row.handlers[0].1)(""), 7);
    }

    #[test]
    fn a_tile_set_to_something_says_what_before_its_chevron() {
        let row: Node<u8> = ListTile::new("Snooze").opens("5 minutes", 3).into();
        let end = &row.children[1];
        assert_eq!(end.tag, "x-end");
        assert_eq!(end.children[0].text.as_deref(), Some("5 minutes"));
        assert_eq!((row.handlers[0].1)(""), 3);
    }

    #[test]
    fn a_tile_with_its_own_end_keeps_it() {
        let row: Node<u8> = ListTile::new("Battery").value("86%").on_tap(1).into();
        assert_eq!(row.children[1].tag, "x-value");
    }
}
