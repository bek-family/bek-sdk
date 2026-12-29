//! A page on a computer: what the pointer is over, which its CSS sees as
//! `:hover`, and the cursor that says what a click does there; the keyboard
//! going from one thing to the next (Tab), acting on it (Enter, Space, the
//! arrows of a slider), a ring round it; and the width a page has in a wide
//! window. A phone keeps none of these, and its pages are drawn as ever.

use bek_dom::css::{self, Env};
use bek_dom::style::Cursor;
use bek_dom::{Document, Element, Limit, Node, NodeId};
use render::{Fonts, Rect};

use crate::reading::{self, Role, Thing};
use crate::{Viewport, element_at, ripple};

/// The widest a page is shown that was made for a phone alone, in its own
/// pixels: a window wider than that has it in its middle.
pub const WIDEST: f32 = 720.0;
/// Wider than any window, for asking what a page does in a wide one.
const WIDE: f32 = 10_000.0;
/// What marks the thing the keyboard is on, for the ring drawn round it.
const MARK: &str = "data-keyboard-on";
const LOOK: &str = include_str!("desktop.css");

/// What the pointer looks like over a place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pointer {
    #[default]
    Arrow,
    /// A hand: a click does something here.
    Hand,
    /// A bar: text is typed here.
    Text,
    Grab,
    Grabbing,
    Forbidden,
    Cross,
    Move,
    Wait,
    /// None at all, as over a film.
    Hidden,
}

/// Which way the keyboard goes on a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Next,
    Before,
}

/// The pointer and the keyboard on a page, kept beside it by who shows it on
/// a computer.
#[derive(Clone, Debug, Default)]
pub struct Desktop {
    /// The page's thing the keyboard is on, and its box, which has the ring.
    on: Option<(NodeId, NodeId)>,
}

impl Desktop {
    /// The page given what it looks like on a computer. Once, after its app
    /// has begun.
    ///
    /// # Errors
    ///
    /// When the page has no room left for it.
    pub fn begin(document: &mut Document) -> Result<Self, Limit> {
        document.add_stylesheet(LOOK)?;
        Ok(Self::default())
    }

    /// The thing the keyboard is on, if a ring is round one.
    #[must_use]
    pub fn on(&self) -> Option<NodeId> {
        self.on.map(|(node, _)| node)
    }

    /// The keyboard gone on to the page's next thing, or back to the one
    /// before; round, past the last. What was typed in gives it up, what is
    /// typed in is given it, and what is out of sight is scrolled to.
    /// Whether there was one.
    pub fn step(&mut self, document: &mut Document, viewport: Viewport, step: Step) -> bool {
        let things = reading::things(document);
        let mut stops = Vec::new();
        for (index, thing) in things.iter().enumerate() {
            if thing.role.takes_tap() && !thing.disabled {
                stops.push(index);
            }
        }
        let Some(next) = next_of(&stops, self.place(document, &things), step) else {
            self.leave(document);
            return false;
        };
        self.go_to(document, viewport, &things[next]);
        true
    }

    /// The keyboard put on `thing`, a ring round it.
    pub fn go_to(&mut self, document: &mut Document, viewport: Viewport, thing: &Thing) {
        self.leave(document);
        self.on = Some((thing.node, thing.place));
        if element(document, thing.node).is_some_and(Element::is_focusable) {
            document.user_focus(thing.node);
        } else if let Some(focused) = document.focused {
            document.user_blur(focused);
        }
        // A field has a ring of its own.
        if thing.role != Role::Field {
            let _ = document.set_attribute(thing.place, MARK, "");
        }
        reading::bring(document, viewport, thing);
    }

    /// The ring taken away: the pointer is used, or the page left.
    pub fn leave(&mut self, document: &mut Document) {
        if let Some((_, place)) = self.on.take() {
            let _ = document.remove_attribute(place, MARK);
        }
    }

    /// Enter or Space on what the keyboard is on: tapped, as by a finger in
    /// its middle. Nothing for a field, whose own the keys are. Whether it
    /// was.
    pub fn press(&self, document: &mut Document) -> bool {
        let Some((node, place)) = self.on else {
            return false;
        };
        let typed = element(document, node).is_none_or(Element::is_field);
        if typed || document.disabled(node) {
            return false;
        }
        let rect = document.last_layout().and_then(|layout| layout.rect_of(place));
        let (x, y) = rect.map_or((0.0, 0.0), |rect| (rect.w / 2.0, rect.h / 2.0));
        document.click(node, x, y);
        true
    }

    /// An arrow on what the keyboard is on: a slider a step on, a menu's
    /// next choice. Whether it changed anything.
    pub fn arrow(&self, document: &mut Document, up: bool) -> bool {
        let Some((node, _)) = self.on else {
            return false;
        };
        if element(document, node).is_some_and(Element::is_select) {
            let (now, most) = (document.selected(node), document.options(node).len());
            let next = if up { now.checked_sub(1) } else { Some(now + 1) };
            let next = next.filter(|next| *next < most);
            return next.is_some_and(|next| document.choose(node, next).is_ok());
        }
        reading::nudge(document, node, up)
    }

    /// Where in `things` the keyboard is: on the one with the ring, or on
    /// the field clicked last.
    fn place(&self, document: &Document, things: &[Thing]) -> Option<usize> {
        let on = document.focused.or(self.on());
        on.and_then(|on| things.iter().position(|thing| thing.node == on))
    }
}

/// The stop after `now`, or before it, or the first there is.
fn next_of(stops: &[usize], now: Option<usize>, step: Step) -> Option<usize> {
    let (first, last) = (*stops.first()?, *stops.last()?);
    Some(match (now, step) {
        (None, Step::Next) => first,
        (None, Step::Before) => last,
        (Some(now), Step::Next) => stops.iter().copied().find(|at| *at > now).unwrap_or(first),
        (Some(now), Step::Before) => {
            stops.iter().rev().copied().find(|at| *at < now).unwrap_or(last)
        }
    })
}

/// The pointer now at `at` on the screen, or off the page: what is under it
/// is hovered, for the page's CSS. Whether that is another than before, the
/// page to be drawn again; and what the pointer looks like there.
pub fn hover(
    document: &mut Document,
    viewport: Viewport,
    fonts: &mut Fonts,
    at: Option<(f32, f32)>,
) -> (bool, Pointer) {
    let at = at.filter(|(x, y)| viewport.rect.contains(*x, *y));
    let under = at.and_then(|at| element_at(document, viewport, fonts, at));
    let changed = document.hovered != under;
    document.hovered = under;
    let (Some(under), Some(at)) = (under, at) else {
        return (changed, Pointer::Arrow);
    };
    let said = document.computed(under).map(|style| style.cursor);
    let pointer = said.and_then(said_pointer).unwrap_or_else(|| {
        let taps = ripple::control_at(document, viewport, fonts, at).is_some();
        if taps { Pointer::Hand } else { Pointer::Arrow }
    });
    (changed, pointer)
}

/// What a page's `cursor` asks for; none when it leaves it to who shows it.
fn said_pointer(cursor: Cursor) -> Option<Pointer> {
    Some(match cursor {
        Cursor::Auto => return None,
        Cursor::Default | Cursor::Help => Pointer::Arrow,
        Cursor::Pointer => Pointer::Hand,
        Cursor::Text => Pointer::Text,
        Cursor::NotAllowed => Pointer::Forbidden,
        Cursor::Grab => Pointer::Grab,
        Cursor::Grabbing => Pointer::Grabbing,
        Cursor::Move => Pointer::Move,
        Cursor::Wait | Cursor::Progress => Pointer::Wait,
        Cursor::Crosshair => Pointer::Cross,
        Cursor::None => Pointer::Hidden,
    })
}

/// Whether a page of this CSS has a look of its own for a wide window: a
/// rule under a `@media` that holds in one and not in one [`WIDEST`] wide.
#[must_use]
pub fn is_made_wide(sheet: &str) -> bool {
    let env = |width: f32, dark: bool| Env { width, height: WIDEST, dark, hover: true };
    css::parse(sheet).rules.iter().any(|rule| {
        [false, true].into_iter().any(|dark| {
            let holds = |width: f32| rule.media.iter().all(|it| it.matches(&env(width, dark)));
            holds(WIDE) && !holds(WIDEST)
        })
    })
}

/// Where in a window's `rect`, drawn at `scale`, a page is shown: all of
/// it, or its middle when it is wider than a page not made for that is read
/// well at. Its sides are whole pixels.
#[must_use]
pub fn column(rect: Rect, scale: f32, made_wide: bool) -> Rect {
    let widest = (WIDEST * scale).round();
    if made_wide || rect.width <= widest {
        return rect;
    }
    let left = ((rect.width - widest) / 2.0).round();
    Rect::new(rect.x + left, rect.y, widest, rect.height)
}

fn element(document: &Document, id: NodeId) -> Option<&Element> {
    document.node(id).and_then(Node::element)
}

#[cfg(test)]
mod tests;
