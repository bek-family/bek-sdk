//! The text field in focus edited as a desktop's is: a caret that blinks
//! where the text goes, put there by a click or the keys; text selected by
//! dragging, a double click (a word), a triple (all of it) or with Shift;
//! what is typed or pasted put in place of what is selected; Backspace
//! and Delete, a word at a time with Control; the selection's text for the
//! clipboard, a password's never. A line too long for its box scrolls
//! sideways to keep the caret in sight, a text area down.
//!
//! The page is the app's; the caret is the system's, as a phone's keyboard
//! is. The embedder keeps an [`Editor`] by the page and hands it what the
//! person does.

mod field;
mod motion;
mod told;

use std::time::{Duration, Instant};

use bek_dom::{Document, NodeId};
use render::{Fonts, Rect};

pub(crate) use field::{Field, HIDDEN, byte_of, caret_box, char_of, shown};
pub use motion::{Erase, Motion};

use crate::Viewport;
use crate::text::Measure;

/// How long the caret shows, and then how long it hides, as GTK's does.
pub const BLINK: Duration = Duration::from_millis(530);
/// How long it blinks after it last moved: then it stays, and wakes no one.
const BLINKS_FOR: Duration = Duration::from_secs(10);

/// What a person does to the field in focus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// The caret moved; with `select`, the selection stretched with it.
    Move {
        to: Motion,
        select: bool,
    },
    /// Text typed or pasted, in place of what is selected.
    Insert(String),
    Erase(Erase),
    SelectAll,
    /// A new line in a text area; a line's text sent.
    Enter,
}

/// What a menu over the field in focus may offer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ability {
    Cut,
    Copy,
    Paste,
    SelectAll,
}

/// Where on the screen the ends of the selection are, for a finger to take
/// one by its handle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ends {
    /// The caret as it is, or would be, at its start and at its end, both
    /// where the caret is with nothing selected: a line of no width.
    pub start: Rect,
    pub end: Rect,
    /// The field's text's box: an end out of it is scrolled out of sight.
    pub field: Rect,
}

/// An end of the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Start,
    End,
}

/// The field in focus, its caret and what is selected in it.
#[derive(Clone, Debug)]
pub struct Editor {
    field: Option<NodeId>,
    /// Its value as last seen: the caret goes to the end of one the app
    /// changes.
    value: String,
    /// Where the selection began, and where the caret is: characters
    /// before them.
    anchor: usize,
    caret: usize,
    /// How far its text is scrolled, sideways and down, in the page's
    /// pixels.
    pub(crate) scroll: (f32, f32),
    /// When the caret last moved: it shows steadily for a while.
    moved: Instant,
    /// Whether the page has the keyboard: no caret shows when it has not.
    active: bool,
    told: told::Told,
}

impl Editor {
    #[must_use]
    pub fn new(now: Instant) -> Self {
        Self {
            field: None,
            value: String::new(),
            anchor: 0,
            caret: 0,
            scroll: (0.0, 0.0),
            moved: now,
            active: true,
            told: told::Told::default(),
        }
    }

    /// The field being edited, if one is.
    #[must_use]
    pub fn field(&self) -> Option<NodeId> {
        self.field
    }

    /// The selection, its start first, in characters; the caret twice when
    /// nothing is selected.
    #[must_use]
    pub fn selection(&self) -> (usize, usize) {
        (self.anchor.min(self.caret), self.anchor.max(self.caret))
    }

    /// The caret, in characters.
    #[must_use]
    pub fn caret(&self) -> usize {
        self.caret
    }

    /// The page given the keyboard, or its taking away: the caret shows
    /// only while it has it.
    pub fn set_active(&mut self, active: bool, now: Instant) {
        self.active = active;
        self.moved = now;
    }

    /// The field in focus followed: one newly focused has its caret at its
    /// end, or all its text selected, for what is typed to take its place, if
    /// it asks for that (`data-select`: a browser's address); one whose value
    /// the app changed has it at its end; either where the app asks for it
    /// to be, if it does (`data-caret`); none, when no text field has the
    /// focus.
    pub fn follow(&mut self, document: &Document, now: Instant) {
        let focused = document.focused.filter(|&id| is_text_field(document, id));
        if focused != self.field {
            self.field = focused;
            self.value = focused.map(|id| document.value(id)).unwrap_or_default();
            self.caret_to_end(now);
            if focused.is_some_and(|id| document.get_attribute(id, "data-select").is_some()) {
                self.anchor = 0;
            }
            self.scroll = (0.0, 0.0);
            self.put_as_asked(document, true, now);
            return;
        }
        if let Some(id) = focused {
            let value = document.value(id);
            let changed = value != self.value;
            if changed {
                self.value = value;
            }
            if !self.put_as_asked(document, changed, now) && changed {
                self.caret_to_end(now);
            }
        }
    }

    /// `action` done to the field in focus: whether it changed anything.
    pub fn act(
        &mut self,
        document: &mut Document,
        fonts: &mut Fonts,
        action: Action,
        now: Instant,
    ) -> bool {
        self.follow(document, now);
        let Some(id) = self.field else {
            return false;
        };
        let Some(field) = Field::of(document, id) else {
            return false;
        };
        let done = match action {
            Action::Move { to, select } => {
                let target = motion::target(self, &field, fonts, (to, select));
                self.move_to(target, select, now)
            }
            Action::Insert(text) => {
                let text = if field.multiline { text } else { one_line(&text) };
                self.replace(document, &field, &text, now)
            }
            Action::Erase(erase) => self.erase(document, &field, fonts, erase, now),
            Action::SelectAll => {
                (self.anchor, self.caret) = (0, self.length());
                self.moved = now;
                true
            }
            Action::Enter if field.multiline => self.replace(document, &field, "\n", now),
            Action::Enter => {
                document.submit(id);
                true
            }
        };
        self.tell(document);
        done
    }

    /// The text selected, for the clipboard: none when nothing is, or in a
    /// password.
    #[must_use]
    pub fn selected_text(&self, document: &Document) -> Option<String> {
        let field = Field::of(document, self.field?)?;
        let (from, to) = self.selection();
        (from < to && !field.password)
            .then(|| self.value.chars().skip(from).take(to - from).collect())
    }

    /// The text selected taken out of the field, for the clipboard: none
    /// when nothing is, from a password, or from a field not to be changed.
    pub fn cut(&mut self, document: &mut Document, now: Instant) -> Option<String> {
        let field = Field::of(document, self.field?)?;
        let text = self.selected_text(document).filter(|_| !field.readonly)?;
        self.replace(document, &field, "", now);
        self.tell(document);
        Some(text)
    }

    /// A press of the button at `at` on the screen, the `count`th in a row:
    /// the field under it given the focus and its caret put there — with
    /// `extend`, the selection stretched to there — its word selected on a
    /// second press, all its text on a third. Pressed elsewhere, the field
    /// in focus loses it. Whether it was on a text field.
    pub fn press(
        &mut self,
        (document, viewport, fonts): (&mut Document, Viewport, &mut Fonts),
        at: (f32, f32),
        (count, extend): (u32, bool),
        now: Instant,
    ) -> bool {
        let (x, y) = viewport.to_page(at.0, at.1);
        let under =
            document.hit(&Measure::new(fonts), x, y).filter(|&id| is_text_field(document, id));
        let Some(id) = under else {
            if self.field.is_some() {
                document.focused = None;
                self.follow(document, now);
            }
            return false;
        };
        document.focus(id);
        self.follow(document, now);
        let Some(field) = Field::of(document, id) else {
            return true;
        };
        let (place, character) = self.found_at(&field, fonts, (x, y));
        match count {
            0 | 1 => self.move_to(place, extend, now),
            2 => {
                let (from, to) = motion::word_around(&self.value, character, field.password);
                (self.anchor, self.caret) = (from, to);
                self.moved = now;
                true
            }
            _ => self.act(document, fonts, Action::SelectAll, now),
        };
        self.tell(document);
        true
    }

    /// A finger's tap at `at` on the screen, the `count`th in a row: as a
    /// [`Editor::press`] on a text field; elsewhere nothing, and the field in
    /// focus keeps it. Whether it was on a text field.
    pub fn tap(
        &mut self,
        (document, viewport, fonts): (&mut Document, Viewport, &mut Fonts),
        at: (f32, f32),
        count: u32,
        now: Instant,
    ) -> bool {
        let under = crate::element_at(document, viewport, fonts, at);
        let usable = |id: &NodeId| {
            let element = document.node(*id).and_then(bek_dom::Node::element);
            element.is_some_and(bek_dom::Element::is_focusable) && is_text_field(document, *id)
        };
        under.as_ref().is_some_and(usable)
            && self.press((document, viewport, fonts), at, (count, false), now)
    }

    /// Whether what is selected is under `at` on the screen: a press there may
    /// be to take it elsewhere.
    pub fn is_selected_at(
        &self,
        (document, viewport, fonts): (&Document, Viewport, &mut Fonts),
        at: (f32, f32),
    ) -> bool {
        let field = self.field.and_then(|id| Field::of(document, id));
        let Some(field) = field.filter(|_| self.anchor != self.caret) else {
            return false;
        };
        let (x, y) = viewport.to_page(at.0, at.1);
        let rect = &field.rect;
        let inside = x >= rect.x && x < rect.x + rect.w && y >= rect.y && y < rect.y + rect.h;
        let (from, to) = self.selection();
        inside && (from..=to).contains(&self.place_at(&field, fonts, (x, y)))
    }

    /// A menu asked for at `at` on the screen (the second button): the
    /// field under it given the focus, what is selected kept when it is
    /// under it, else the caret put there. Whether it was on a text field.
    pub fn context(
        &mut self,
        (document, viewport, fonts): (&mut Document, Viewport, &mut Fonts),
        at: (f32, f32),
        now: Instant,
    ) -> bool {
        if self.is_selected_at((document, viewport, fonts), at) {
            return true;
        }
        self.press((document, viewport, fonts), at, (1, false), now)
    }

    /// What may be done to the field in focus now; none, with no field in
    /// focus.
    #[must_use]
    pub fn abilities(&self, document: &Document) -> Option<Vec<Ability>> {
        let field = Field::of(document, self.field?)?;
        let copy = self.selected_text(document).is_some();
        let able = [
            (Ability::Cut, copy && !field.readonly),
            (Ability::Copy, copy),
            (Ability::Paste, !field.readonly),
            (Ability::SelectAll, !self.value.is_empty()),
        ];
        Some(able.into_iter().filter_map(|(ability, may)| may.then_some(ability)).collect())
    }

    /// The button, pressed on the field in focus, moved to `at`: the
    /// selection stretched to there.
    pub fn drag(
        &mut self,
        (document, viewport, fonts): (&Document, Viewport, &mut Fonts),
        at: (f32, f32),
        now: Instant,
    ) -> bool {
        let place = self.place_on_screen((document, viewport, fonts), at);
        place.is_some_and(|place| self.move_to(place, true, now))
    }

    /// Where the selection's ends are on the screen, by the page's last
    /// layout; none, with no field in focus.
    pub fn ends(
        &self,
        (document, viewport, fonts): (&Document, Viewport, &mut Fonts),
    ) -> Option<Ends> {
        let field = Field::of(document, self.field?)?;
        let paragraph = field.on_page(fonts, &self.value);
        let text = shown(&self.value, field.password);
        let line = paragraph.caret(0).height;
        let left = field.rect.x - self.scroll.0;
        let top = field.rect.y + field.first_line(field.rect.h, line) - self.scroll.1;
        let (scale, screen) = (viewport.factor(), viewport.rect);
        let on_screen = |x: f32, y: f32, width: f32, height: f32| {
            Rect::new(screen.x + x * scale, screen.y + y * scale, width * scale, height * scale)
        };
        let at = |index: usize| {
            let place = paragraph.caret(byte_of(&text, index));
            let (down, height) = caret_box(place, field.font.size);
            on_screen(left + place.x, top + down, 0.0, height)
        };
        let (from, to) = self.selection();
        let box_ = &field.rect;
        let field = on_screen(box_.x, box_.y, box_.w, box_.h);
        Some(Ends { start: at(from), end: at(to), field })
    }

    /// The selection taken by its `end`, which then goes with a finger
    /// ([`Editor::stretch`]), the other staying.
    pub fn take(&mut self, end: End) {
        let (from, to) = self.selection();
        (self.anchor, self.caret) = if end == End::Start { (to, from) } else { (from, to) };
    }

    /// The end of the selection taken put at `at` on the screen, on its
    /// other's other side if it is past it, but not on it: something stays
    /// selected. Whether it moved.
    pub fn stretch(
        &mut self,
        (document, viewport, fonts): (&Document, Viewport, &mut Fonts),
        at: (f32, f32),
        now: Instant,
    ) -> bool {
        let Some(place) = self.place_on_screen((document, viewport, fonts), at) else {
            return false;
        };
        place != self.anchor && self.move_to(place, true, now)
    }

    /// The caret put at `at` on the screen, wherever that is of its field:
    /// carried there by a finger. Whether it moved.
    pub fn carry(
        &mut self,
        (document, viewport, fonts): (&Document, Viewport, &mut Fonts),
        at: (f32, f32),
        now: Instant,
    ) -> bool {
        let place = self.place_on_screen((document, viewport, fonts), at);
        place.is_some_and(|place| self.move_to(place, false, now))
    }

    /// Nothing selected any more, the caret where the selection ended.
    /// Whether anything was.
    pub fn let_go(&mut self, now: Instant) -> bool {
        let (from, to) = self.selection();
        from != to && self.move_to(to, false, now)
    }

    /// The character of the field in focus that `at` of the screen is
    /// before.
    fn place_on_screen(
        &self,
        (document, viewport, fonts): (&Document, Viewport, &mut Fonts),
        at: (f32, f32),
    ) -> Option<usize> {
        let field = Field::of(document, self.field?)?;
        Some(self.place_at(&field, fonts, viewport.to_page(at.0, at.1)))
    }

    /// Whether the caret shows now: steadily for a while after it moved,
    /// then blinking, then steadily again.
    #[must_use]
    pub fn caret_on(&self, now: Instant) -> bool {
        let since = now.saturating_duration_since(self.moved);
        self.active
            && (since >= BLINKS_FOR || (since.as_millis() / BLINK.as_millis()).is_multiple_of(2))
    }

    /// When the caret next shows or hides, for the page to be drawn then;
    /// none when it does not blink.
    #[must_use]
    pub fn next_blink(&self, now: Instant) -> Option<Instant> {
        if self.field.is_none() || !self.active {
            return None;
        }
        let since = now.saturating_duration_since(self.moved);
        if since >= BLINKS_FOR {
            return None;
        }
        let blinks = since.as_millis() / BLINK.as_millis() + 1;
        Some(self.moved + BLINK * u32::try_from(blinks).unwrap_or(u32::MAX))
    }

    fn length(&self) -> usize {
        self.value.chars().count()
    }

    fn caret_to_end(&mut self, now: Instant) {
        let end = self.length();
        (self.anchor, self.caret, self.moved) = (end, end, now);
    }

    /// The caret moved to `place`; the selection stretched with it, or
    /// gone.
    fn move_to(&mut self, place: usize, select: bool, now: Instant) -> bool {
        let place = place.min(self.length());
        let moved = place != self.caret || (!select && self.anchor != place);
        self.caret = place;
        if !select {
            self.anchor = place;
        }
        self.moved = now;
        moved
    }

    /// The character a click at (`x`, `y`) on the page lands before.
    fn place_at(&self, field: &Field, fonts: &mut Fonts, at: (f32, f32)) -> usize {
        self.found_at(field, fonts, at).0
    }

    /// The character a click at (`x`, `y`) on the page lands before, the
    /// nearer side of the one it is on; and that one.
    fn found_at(&self, field: &Field, fonts: &mut Fonts, (x, y): (f32, f32)) -> (usize, usize) {
        let paragraph = field.on_page(fonts, &self.value);
        let line = paragraph.caret(0).height;
        let left = x - field.rect.x + self.scroll.0;
        let top = field.rect.y + field.first_line(field.rect.h, line) - self.scroll.1;
        let down = if field.multiline { y - top } else { line / 2.0 };
        let shown = shown(&self.value, field.password);
        let byte = paragraph.offset_at(left, down);
        let place = char_of(&shown, byte);
        let past = paragraph.caret(byte).x > left;
        (place, if past { place.saturating_sub(1) } else { place })
    }

    /// What is selected given way to `text`, as far as `maxlength` lets
    /// it; the caret after it.
    fn replace(
        &mut self,
        document: &mut Document,
        field: &Field,
        text: &str,
        now: Instant,
    ) -> bool {
        let Some(id) = self.field.filter(|_| !field.readonly) else {
            return false;
        };
        let (from, to) = self.selection();
        let length = self.length();
        let room =
            field.max_chars.map_or(usize::MAX, |most| most.saturating_sub(length - (to - from)));
        let text: String = text.chars().take(room).collect();
        if text.is_empty() && from == to {
            return false;
        }
        let value: String = self
            .value
            .chars()
            .take(from)
            .chain(text.chars())
            .chain(self.value.chars().skip(to))
            .collect();
        if document.type_text(id, &value).is_err() {
            return false;
        }
        let caret = from + text.chars().count();
        (self.value, self.anchor, self.caret, self.moved) = (value, caret, caret, now);
        true
    }

    /// The selection taken out; with none, what `erase` reaches from the
    /// caret.
    fn erase(
        &mut self,
        document: &mut Document,
        field: &Field,
        fonts: &mut Fonts,
        erase: Erase,
        now: Instant,
    ) -> bool {
        if field.readonly {
            return false;
        }
        if self.anchor == self.caret {
            let to = motion::target(self, field, fonts, (erase.motion(), false));
            self.anchor = to;
        }
        self.replace(document, field, "", now)
    }
}

/// Whether `id` is a field text is typed in: not a slider.
fn is_text_field(document: &Document, id: NodeId) -> bool {
    document
        .node(id)
        .and_then(bek_dom::Node::element)
        .is_some_and(|element| element.is_field() && element.input_type() != "range")
}

/// Text for a field of one line: its line breaks spaces, as a browser
/// pastes into one.
fn one_line(text: &str) -> String {
    text.replace("\r\n", " ").replace(['\n', '\r'], " ")
}

#[cfg(test)]
mod tests;
