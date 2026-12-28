//! Parts of a page beside its rows: its first card, a sentence to know, a
//! tag, quick actions, its main action at its foot, and a sheet with a title.

use super::{Node, icon};

/// The page's first card, deep in colour: what matters most now.
#[must_use]
pub fn hero<M>(children: impl IntoIterator<Item = Node<M>>) -> Node<M> {
    Node::new("x-hero").children(children)
}

/// A colour of the design's by what it says, each on its own soft ground.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Soft {
    #[default]
    Mint,
    Sky,
    Iris,
    Amber,
    Danger,
}

impl Soft {
    /// Its class, on a tile, an avatar or a tag.
    #[must_use]
    pub fn class(self) -> &'static str {
        match self {
            Soft::Mint => "mint",
            Soft::Sky => "sky",
            Soft::Iris => "iris",
            Soft::Amber => "amber",
            Soft::Danger => "danger",
        }
    }
}

/// An icon on a tile of a soft colour.
#[must_use]
pub fn soft_tile<M>(icon_name: &str, soft: Soft) -> Node<M> {
    Node::new("x-tile").class(soft.class()).child(drawn(icon_name))
}

/// An icon as the design draws it: in lines, all but the handset, the star
/// and the shield.
fn drawn<M>(icon_name: &str) -> Node<M> {
    icon(icon_name).class_if("filled", matches!(icon_name, "call" | "star" | "shield"))
}

/// A few words that mark something.
#[must_use]
pub fn tag<M>(words: impl Into<String>, soft: Soft) -> Node<M> {
    Node::new("x-tag").class(soft.class()).text(words)
}

/// A sentence to know, with its icon.
#[must_use]
pub fn note<M>(icon_name: &str, words: impl Into<String>) -> Node<M> {
    Node::new("x-note").child(icon(icon_name)).child(Node::new("span").text(words))
}

/// A warning about someone or something: what it is, why, and what one can
/// do about it.
#[must_use]
pub fn alert<M>(
    title: impl Into<String>,
    words: impl Into<String>,
    buttons: impl IntoIterator<Item = Node<M>>,
) -> Node<M> {
    let title = Node::new("b").child(icon("shield")).child(Node::new("span").text(title));
    let buttons = Node::new("x-hbox").children(buttons);
    Node::new("x-alert").child(title).child(Node::new("p").text(words)).child(buttons)
}

/// A soft button of an icon, at a row's end; `name` for a screen reader.
#[must_use]
pub fn act<M: Clone + 'static>(icon_name: &str, name: impl Into<String>, message: M) -> Node<M> {
    Node::new("x-act").attr("aria-label", name).child(icon(icon_name)).on_tap(message)
}

/// Things to do side by side, each a card made by [`action`].
#[must_use]
pub fn acts<M>(actions: impl IntoIterator<Item = Node<M>>) -> Node<M> {
    Node::new("x-acts").children(actions)
}

/// One of them: its icon over its words.
#[must_use]
pub fn action<M: Clone + 'static>(
    icon_name: &str,
    words: impl Into<String>,
    message: M,
) -> Node<M> {
    let words = Node::new("span").text(words);
    Node::new("div").attr("role", "button").child(drawn(icon_name)).child(words).on_tap(message)
}

/// The page's main action, or two, wide at its foot.
#[must_use]
pub fn foot<M>(buttons: impl IntoIterator<Item = Node<M>>) -> Node<M> {
    Node::new("x-foot").children(buttons)
}

/// A sheet over the dimmed page: its title, the button that shuts it, named
/// `close`, and what it holds. A tap beside it shuts it too.
#[must_use]
pub fn titled_sheet<M: Clone + 'static>(
    title: impl Into<String>,
    (close, shut): (impl Into<String>, M),
    children: impl IntoIterator<Item = Node<M>>,
) -> Node<M> {
    let button = icon("close").attr("aria-label", close).on_tap(shut.clone());
    let bar = Node::new("x-app-bar").child(Node::new("span").text(title)).child(button);
    let sheet = super::sheet([bar]).children(children);
    Node::new("x-over").child(Node::new("x-veil").on_tap(shut)).child(sheet)
}

/// A sheet over the dimmed page that asks before something is done to one
/// person or thing: `picture`, theirs, and on it the icon of what is done
/// (`mark`); `title`, what is asked; `words`, what comes of it; and what
/// follows: a note, and the buttons. A tap beside it sends `shut`.
#[must_use]
pub fn asking_sheet<M: Clone + 'static>(
    (picture, mark): (Node<M>, &str),
    (title, words): (impl Into<String>, impl Into<String>),
    shut: M,
    children: impl IntoIterator<Item = Node<M>>,
) -> Node<M> {
    let picture = picture.child(Node::new("x-mark").child(icon(mark)));
    let asked = Node::new("x-ask")
        .child(picture)
        .child(Node::new("b").text(title))
        .child(Node::new("p").text(words))
        .children(children);
    let sheet = super::sheet([asked]);
    Node::new("x-over").child(Node::new("x-veil").on_tap(shut)).child(sheet)
}
