//! Widgets that hold others and set them out: the page, its title,
//! sections and cards, columns and rows; and the smallest ones: text,
//! icons, tiles, dividers.

use super::node::Node;

/// A color of Bek UI's palette, for a tile or an avatar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tint {
    Blue,
    Green,
    Purple,
    Orange,
    Teal,
    Pink,
    Grass,
    Indigo,
    Grey,
    Red,
}

impl Tint {
    /// Its token, as CSS reads it.
    #[must_use]
    pub fn token(self) -> &'static str {
        match self {
            Tint::Blue => "var(--bek-blue)",
            Tint::Green => "var(--bek-green)",
            Tint::Purple => "var(--bek-purple)",
            Tint::Orange => "var(--bek-orange)",
            Tint::Teal => "var(--bek-teal)",
            Tint::Pink => "var(--bek-pink)",
            Tint::Grass => "var(--bek-grass)",
            Tint::Indigo => "var(--bek-indigo)",
            Tint::Grey => "var(--bek-grey)",
            Tint::Red => "var(--bek-red)",
        }
    }
}

/// The page: the grey ground, the whole screen high.
#[must_use]
pub fn page<M>(children: impl IntoIterator<Item = Node<M>>) -> Node<M> {
    Node::new("x-page").children(children)
}

/// A page's title, large.
#[must_use]
pub fn title<M>(text: impl Into<String>) -> Node<M> {
    Node::new("x-title").text(text)
}

/// A section's caption, small, over it.
#[must_use]
pub fn caption<M>(text: impl Into<String>) -> Node<M> {
    Node::new("x-caption").text(text)
}

/// A section's heading over its card, with `end` at its right: how many
/// there are, or what to do with them.
#[must_use]
pub fn caption_with<M>(text: impl Into<String>, end: impl Into<Node<M>>) -> Node<M> {
    Node::new("x-caption").class("ended").child(Node::new("span").text(text)).child(end)
}

/// Rows grouped on a card.
#[must_use]
pub fn section<M>(rows: impl IntoIterator<Item = Node<M>>) -> Node<M> {
    Node::new("x-section").children(rows)
}

/// A card of the app's own content.
#[must_use]
pub fn card<M>(children: impl IntoIterator<Item = Node<M>>) -> Node<M> {
    Node::new("x-card").children(children)
}

/// Its children one under another, a gap between them.
#[must_use]
pub fn column<M>(children: impl IntoIterator<Item = Node<M>>) -> Node<M> {
    Node::new("x-vbox").children(children)
}

/// Its children side by side, a gap between them, wrapping when they do
/// not fit.
#[must_use]
pub fn row<M>(children: impl IntoIterator<Item = Node<M>>) -> Node<M> {
    Node::new("x-hbox").children(children)
}

/// Room that grows: in a row, what follows it goes to the end.
#[must_use]
pub fn spacer<M>() -> Node<M> {
    Node::new("x-spacer")
}

/// A thin line between things.
#[must_use]
pub fn divider<M>() -> Node<M> {
    Node::new("x-divider")
}

/// Words.
#[must_use]
pub fn text<M>(text: impl Into<String>) -> Node<M> {
    Node::new("span").text(text)
}

/// Words that stand out: a heading of the page's own.
#[must_use]
pub fn heading<M>(text: impl Into<String>) -> Node<M> {
    Node::new("h2").text(text)
}

/// An icon, by its name in Material Symbols: `wifi`, `delete`.
#[must_use]
pub fn icon<M>(name: &str) -> Node<M> {
    Node::new("x-icon").text(name)
}

/// An icon on a colored tile, white.
#[must_use]
pub fn tile<M>(name: &str, tint: Tint) -> Node<M> {
    Node::new("x-tile").var("--tint", tint.token()).child(icon(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tile_is_its_icon_on_its_tint() {
        let tile: Node<()> = tile("wifi", Tint::Blue);
        assert_eq!(tile.tag, "x-tile");
        assert_eq!(tile.attrs, [("style".to_owned(), "--tint: var(--bek-blue)".to_owned())]);
        assert_eq!(tile.children[0].text.as_deref(), Some("wifi"));
    }
}
