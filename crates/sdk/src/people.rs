//! The people an app shows, as every app of the phone does: their contact
//! by a number, their picture (their own, or their name's first letter on
//! one of the design's soft colours), and who they are to the person. The
//! words are the app's, in its translations: `kin-family`, `kin-friend`,
//! `kin-classmate`, `kin-teacher`.

use crate::bek::phone::contacts;
pub use crate::bek::phone::contacts::{Card, Kin};
use crate::i18n::t;
use crate::number;
use crate::ui::{Node, icon};

/// How many pixels a side a picture is asked in: one in a list, and one
/// that is its page's.
const SMALL: u32 = 160;
const LARGE: u32 = 512;

/// The colours a picture without a photo may have (`x-avatar`'s classes),
/// one picked by the name: the same name is always on the same one, in
/// every app, and on the phone's call screen.
const COLOURS: [&str; 4] = ["mint", "iris", "amber", "sky"];

/// Who has a number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Who<'a> {
    /// A contact.
    Known(&'a Card),
    /// No contact's: a service, by its short number or its name.
    Service,
    /// No contact's, of a person the phone does not know.
    Stranger,
}

impl<'a> Who<'a> {
    /// Who of `cards` has `number`.
    #[must_use]
    pub fn of(cards: &'a [Card], number: &str) -> Self {
        match find(cards, number) {
            Some(card) => Who::Known(card),
            None if number::is_service(number) => Who::Service,
            None => Who::Stranger,
        }
    }

    /// Their contact, if they are one.
    #[must_use]
    pub fn card(self) -> Option<&'a Card> {
        match self {
            Who::Known(card) => Some(card),
            _ => None,
        }
    }

    /// Their picture in a list.
    #[must_use]
    pub fn picture<M>(self) -> Node<M> {
        self.pictured(SMALL)
    }

    /// Their picture on a page of theirs.
    #[must_use]
    pub fn portrait<M>(self) -> Node<M> {
        self.pictured(LARGE).class("large")
    }

    /// Their row in a list: their picture, `words` (an `x-text`), and at its
    /// end what `ends` has.
    #[must_use]
    pub fn row<M>(self, words: Node<M>, ends: impl IntoIterator<Item = Node<M>>) -> Node<M> {
        let line = Node::new("x-line").child(words).children(ends);
        Node::new("x-row").class("led person").child(self.picture()).child(line)
    }

    /// Whose a page is: their portrait over `name`, and `under` it who they
    /// are.
    #[must_use]
    pub fn profile<M>(self, name: impl Into<String>, under: impl Into<String>) -> Node<M> {
        Node::new("x-profile")
            .child(self.portrait())
            .child(Node::new("b").text(name))
            .child(Node::new("small").text(under))
    }

    fn pictured<M>(self, side: u32) -> Node<M> {
        let round = Node::new("x-avatar");
        match self {
            Who::Known(card) => match photo(card, side) {
                Some(photo) => round.child(photo),
                None => round.class(colour(&card.name)).text(initial(&card.name)),
            },
            Who::Service => round.class("sky").child(icon("storefront")),
            Who::Stranger => round.class("danger").child(icon("warning")),
        }
    }
}

/// `cards` side by side, their pictures over their names; `make` is given
/// one that is tapped.
#[must_use]
pub fn faces<'a, M: Clone + 'static>(
    cards: impl IntoIterator<Item = &'a Card>,
    make: impl Fn(&Card) -> M,
) -> Node<M> {
    let face = |card: &Card| {
        let picture = Who::Known(card).picture();
        let name = Node::new("span").text(&card.name);
        Node::new("x-face").attr("role", "button").child(picture).child(name).on_tap(make(card))
    };
    Node::new("x-faces").children(cards.into_iter().map(face))
}

/// The contact of `cards` whose number `number` is.
#[must_use]
pub fn find<'a>(cards: &'a [Card], number: &str) -> Option<&'a Card> {
    let exact = cards.iter().find(|card| card.number == number);
    exact.or_else(|| cards.iter().find(|card| number::same(&card.number, number)))
}

/// `card`'s photo, if they have one.
#[must_use]
pub fn photo<M>(card: &Card, side: u32) -> Option<Node<M>> {
    let has = card.picture != 0;
    let handle = has.then(|| contacts::picture(&card.number, side)).flatten()?;
    Some(Node::new("img").attr("src", handle.to_string()))
}

/// The letter on a name's picture: its first letter, in capitals; `#` for a
/// name that is a number, or is empty.
#[must_use]
pub fn initial(name: &str) -> String {
    match name.trim_start().chars().next() {
        Some(first) if first.is_alphabetic() => first.to_uppercase().collect(),
        _ => "#".to_owned(),
    }
}

/// The colour of a name's picture.
#[must_use]
pub fn colour(name: &str) -> &'static str {
    let sum = name.bytes().fold(0u32, |sum, byte| sum.wrapping_mul(31).wrapping_add(byte.into()));
    COLOURS[sum as usize % COLOURS.len()]
}

/// Who they are to the person, in the app's words; none when it is not
/// said.
#[must_use]
pub fn kin(kin: Kin) -> Option<String> {
    let key = match kin {
        Kin::None => return None,
        Kin::Family => "kin-family",
        Kin::Friend => "kin-friend",
        Kin::Classmate => "kin-classmate",
        Kin::Teacher => "kin-teacher",
    };
    Some(t(key))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(name: &str, number: &str) -> Card {
        Card {
            name: name.to_owned(),
            number: number.to_owned(),
            full_name: String::new(),
            email: String::new(),
            kin: Kin::None,
            favourite: false,
            emergency: false,
            ringtone: String::new(),
            picture: 0,
        }
    }

    #[test]
    fn a_number_is_a_contacts_a_services_or_a_strangers() {
        let cards = [card("Aziza", "901234567"), card("Bobur", "+998935551122")];
        assert_eq!(Who::of(&cards, "+998901234567").card(), Some(&cards[0]));
        assert_eq!(Who::of(&cards, "+998935551122"), Who::Known(&cards[1]));
        assert_eq!(Who::of(&cards, "1050"), Who::Service);
        assert_eq!(Who::of(&cards, "+998935551234"), Who::Stranger);
    }

    #[test]
    fn a_picture_has_the_names_first_letter_on_the_names_own_colour() {
        assert_eq!((initial("aziza"), initial(" ольга")), ("A".to_owned(), "О".to_owned()));
        assert_eq!((initial("+998 90"), initial("")), ("#".to_owned(), "#".to_owned()));
        assert_eq!(colour("Aziza"), colour("Aziza"));
        assert!(COLOURS.contains(&colour("")));
    }
}
