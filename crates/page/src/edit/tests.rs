use std::time::{Duration, Instant};

use bek_dom::{Document, NodeId, ROOT};
use render::{Canvas, Fonts, Rect};

use super::{Action, BLINK, Editor, End, Ends, Erase, Motion};
use crate::{Images, Viewport, draw_editing};

/// A page of fields, one under another, each 200 pixels wide.
struct Page {
    document: Document,
    editor: Editor,
    fonts: Fonts,
    now: Instant,
}

impl Page {
    fn new() -> Self {
        let mut document = Document::new();
        let markup = "<input id='name'><input id='pin' type='password'>\
                      <textarea id='notes'></textarea><input id='short' maxlength='3'>\
                      <input id='fixed' readonly value='abc def'><p id='text'>Hello</p>";
        document.set_markup(ROOT, markup).unwrap().unwrap();
        let sheet = "body { margin: 0; } input, textarea { display: block; width: 200px; \
                     height: 40px; padding: 0 10px; border: 0; font-size: 16px; } \
                     textarea { height: 100px; }";
        document.add_stylesheet(sheet).unwrap();
        let now = Instant::now();
        let mut page = Self { document, editor: Editor::new(now), fonts: Fonts::new(), now };
        page.draw();
        page
    }

    fn id(&self, name: &str) -> NodeId {
        self.document.element_by_id(name).unwrap()
    }

    fn viewport() -> Viewport {
        Viewport::new(Rect::new(0.0, 0.0, 400.0, 600.0), false)
    }

    fn draw(&mut self) {
        let mut canvas = Canvas::new(400, 600);
        let parts = (&mut canvas, &mut self.fonts, &Images::default());
        draw_editing(&mut self.document, Self::viewport(), parts, &mut self.editor, self.now);
    }

    fn focus(&mut self, name: &str) {
        let id = self.id(name);
        self.document.focus(id);
        self.draw();
    }

    fn act(&mut self, action: Action) -> bool {
        self.editor.act(&mut self.document, &mut self.fonts, action, self.now)
    }

    fn typed(&mut self, text: &str) {
        self.act(Action::Insert(text.to_owned()));
    }

    fn go(&mut self, to: Motion, select: bool) {
        self.act(Action::Move { to, select });
    }

    fn value(&self, name: &str) -> String {
        self.document.value(self.id(name))
    }

    fn ends(&mut self) -> Ends {
        self.editor.ends((&self.document, Self::viewport(), &mut self.fonts)).unwrap()
    }

    /// The end of the selection taken, or else the caret, moved by a finger.
    fn finger(&mut self, taken: bool, at: (f32, f32)) -> bool {
        let parts = (&self.document, Self::viewport(), &mut self.fonts);
        if taken {
            self.editor.stretch(parts, at, self.now)
        } else {
            self.editor.carry(parts, at, self.now)
        }
    }

    fn press(&mut self, at: (f32, f32), count: u32) -> bool {
        let parts = (&mut self.document, Self::viewport(), &mut self.fonts);
        self.editor.press(parts, at, (count, false), self.now)
    }
}

#[test]
fn text_goes_where_the_caret_is() {
    let mut page = Page::new();
    page.focus("name");
    page.typed("salom");
    page.go(Motion::Left, false);
    page.go(Motion::Left, false);
    page.typed("X");
    assert_eq!(page.value("name"), "salXom");
    assert_eq!(page.editor.caret(), 4);
    page.go(Motion::Start, false);
    page.typed(">");
    page.go(Motion::End, false);
    page.typed("<");
    assert_eq!(page.value("name"), ">salXom<");
}

#[test]
fn what_is_selected_gives_way_to_what_is_typed() {
    let mut page = Page::new();
    page.focus("name");
    page.typed("salom dunyo");
    page.go(Motion::WordLeft, true);
    assert_eq!(page.editor.selection(), (6, 11));
    page.typed("bek");
    assert_eq!(page.value("name"), "salom bek");
    page.act(Action::SelectAll);
    page.typed("yangi");
    assert_eq!(page.value("name"), "yangi");
    page.go(Motion::Left, true);
    page.go(Motion::Left, true);
    page.go(Motion::Right, false);
    assert_eq!(page.editor.selection(), (5, 5), "an arrow goes to the selection's end");
}

#[test]
fn backspace_and_delete_take_a_letter_or_a_word() {
    let mut page = Page::new();
    page.focus("name");
    page.typed("salom dunyo");
    page.act(Action::Erase(Erase::WordBack));
    assert_eq!(page.value("name"), "salom ");
    page.act(Action::Erase(Erase::Back));
    assert_eq!(page.value("name"), "salom");
    page.go(Motion::Start, false);
    page.act(Action::Erase(Erase::Forward));
    assert_eq!(page.value("name"), "alom");
    page.act(Action::Erase(Erase::WordForward));
    assert_eq!(page.value("name"), "");
    assert!(!page.act(Action::Erase(Erase::Back)), "nothing to take");
}

#[test]
fn a_selection_is_copied_and_cut_but_never_a_passwords() {
    let mut page = Page::new();
    page.focus("name");
    page.typed("salom dunyo");
    assert_eq!(page.editor.selected_text(&page.document), None, "nothing selected");
    page.go(Motion::WordLeft, true);
    assert_eq!(page.editor.selected_text(&page.document).as_deref(), Some("dunyo"));
    let cut = page.editor.cut(&mut page.document, page.now);
    assert_eq!(cut.as_deref(), Some("dunyo"));
    assert_eq!(page.value("name"), "salom ");
    page.focus("pin");
    page.typed("hunter2");
    page.act(Action::SelectAll);
    assert_eq!(page.editor.selected_text(&page.document), None);
    assert_eq!(page.editor.cut(&mut page.document, page.now), None);
    assert_eq!(page.value("pin"), "hunter2");
}

#[test]
fn a_field_keeps_its_rules() {
    let mut page = Page::new();
    page.focus("short");
    page.typed("abcdef");
    assert_eq!(page.value("short"), "abc", "maxlength");
    page.focus("fixed");
    page.typed("x");
    page.act(Action::Erase(Erase::Back));
    assert_eq!(page.value("fixed"), "abc def", "readonly");
    page.go(Motion::WordLeft, true);
    assert_eq!(page.editor.selected_text(&page.document).as_deref(), Some("def"), "but copied");
    page.focus("name");
    page.typed("one\ntwo\r\nthree");
    assert_eq!(page.value("name"), "one two three", "a line takes no breaks");
}

#[test]
fn a_text_area_takes_lines_and_moves_over_them() {
    let mut page = Page::new();
    page.focus("notes");
    page.typed("one");
    page.act(Action::Enter);
    page.typed("two");
    assert_eq!(page.value("notes"), "one\ntwo");
    page.draw();
    page.go(Motion::Up, false);
    assert_eq!(page.editor.caret(), 3, "up to the end of the line above");
    page.go(Motion::LineStart, false);
    assert_eq!(page.editor.caret(), 0);
    page.go(Motion::Right, false);
    page.go(Motion::Down, false);
    assert_eq!(page.editor.caret(), 5, "down, as far across");
    page.go(Motion::LineEnd, false);
    assert_eq!(page.editor.caret(), 7);
}

#[test]
fn the_caret_goes_to_the_end_of_a_value_the_app_changes() {
    let mut page = Page::new();
    page.focus("name");
    page.typed("abc");
    page.go(Motion::Start, false);
    let id = page.id("name");
    page.document.type_text(id, "generated").unwrap();
    page.draw();
    assert_eq!(page.editor.caret(), 9);
}

#[test]
fn a_click_puts_the_caret_and_more_clicks_select() {
    let mut page = Page::new();
    page.focus("name");
    page.typed("salom dunyo");
    page.draw();
    assert!(page.press((11.0, 20.0), 1), "on the field");
    assert_eq!(page.editor.selection(), (0, 0), "its start");
    assert!(page.press((190.0, 20.0), 1));
    assert_eq!(page.editor.selection(), (11, 11), "past its text: its end");
    page.press((20.0, 20.0), 2);
    assert_eq!(page.editor.selection(), (0, 5), "a double click: the word");
    page.press((20.0, 20.0), 3);
    assert_eq!(page.editor.selection(), (0, 11), "a triple: all of it");
    page.press((11.0, 60.0), 1);
    assert_eq!(page.editor.field(), Some(page.id("pin")), "another field takes the focus");
    assert!(!page.press((300.0, 500.0), 1), "nowhere");
    assert_eq!((page.editor.field(), page.document.focused), (None, None), "loses it");
}

#[test]
fn a_field_that_asks_for_it_has_its_text_selected_as_it_takes_the_focus() {
    let mut page = Page::new();
    let name = page.id("name");
    page.document.set_attribute(name, "value", "https://example.org").unwrap();
    page.document.set_attribute(name, "data-select", "").unwrap();
    page.focus("name");
    assert_eq!(page.editor.selection(), (0, 19));
    page.typed("s");
    page.typed("alom");
    assert_eq!(page.value("name"), "salom", "in its place, and then after it");
}

#[test]
fn a_dragged_press_selects() {
    let mut page = Page::new();
    page.focus("name");
    page.typed("salom dunyo");
    page.draw();
    page.press((11.0, 20.0), 1);
    let parts = (&page.document, Page::viewport(), &mut page.fonts);
    assert!(page.editor.drag(parts, (190.0, 20.0), page.now));
    assert_eq!(page.editor.selection(), (0, 11));
}

#[test]
fn a_long_line_scrolls_to_its_caret() {
    let mut page = Page::new();
    page.focus("name");
    page.typed(&"long ".repeat(30));
    page.draw();
    assert!(page.editor.scroll.0 > 0.0, "the end in sight");
    page.go(Motion::Start, false);
    page.draw();
    assert_eq!(page.editor.scroll.0, 0.0, "and the start again");
}

#[test]
fn the_caret_blinks_for_a_while_then_stays() {
    let mut page = Page::new();
    page.focus("name");
    let moved = page.now;
    assert!(page.editor.caret_on(moved));
    assert!(!page.editor.caret_on(moved + BLINK));
    assert!(page.editor.caret_on(moved + BLINK * 2));
    assert_eq!(page.editor.next_blink(moved), Some(moved + BLINK));
    assert_eq!(page.editor.next_blink(moved + BLINK), Some(moved + BLINK * 2));
    let later = moved + Duration::from_secs(11);
    assert!(page.editor.caret_on(later));
    assert_eq!(page.editor.next_blink(later), None, "no one woken for it");
    page.editor.set_active(false, moved);
    assert!(!page.editor.caret_on(moved), "none without the keyboard");
    assert_eq!(page.editor.next_blink(moved), None);
}

#[test]
fn the_caret_is_drawn_while_it_shows() {
    let mut page = Page::new();
    page.focus("name");
    let mut shot = |now: Instant| {
        let mut canvas = Canvas::new(400, 600);
        let parts = (&mut canvas, &mut page.fonts, &Images::default());
        draw_editing(&mut page.document, Page::viewport(), parts, &mut page.editor, now);
        canvas
    };
    let (shown, hidden) = (shot(page.now), shot(page.now + BLINK));
    assert_ne!(shown.pixel(11, 20), hidden.pixel(11, 20), "the caret at the text's start");
    assert_eq!(shown.pixel(100, 20), hidden.pixel(100, 20), "and nothing else");
}

#[test]
fn a_menu_offers_what_may_be_done() {
    use super::Ability::{Copy, Cut, Paste, SelectAll};
    let mut page = Page::new();
    assert_eq!(page.editor.abilities(&page.document), None, "no field in focus");
    page.focus("name");
    assert_eq!(page.editor.abilities(&page.document), Some(vec![Paste]));
    page.typed("salom dunyo");
    page.go(Motion::WordLeft, true);
    assert_eq!(page.editor.abilities(&page.document), Some(vec![Cut, Copy, Paste, SelectAll]));
    page.focus("fixed");
    page.act(Action::SelectAll);
    assert_eq!(page.editor.abilities(&page.document), Some(vec![Copy, SelectAll]), "read only");
    page.focus("pin");
    page.typed("hunter2");
    page.act(Action::SelectAll);
    assert_eq!(page.editor.abilities(&page.document), Some(vec![Paste, SelectAll]), "a secret");
}

#[test]
fn a_menus_click_keeps_what_is_selected_under_it() {
    let mut page = Page::new();
    page.focus("name");
    page.typed("salom dunyo");
    page.act(Action::SelectAll);
    page.draw();
    let parts = (&page.document, Page::viewport(), &mut page.fonts);
    assert!(page.editor.is_selected_at(parts, (20.0, 20.0)));
    let parts = (&mut page.document, Page::viewport(), &mut page.fonts);
    assert!(page.editor.context(parts, (20.0, 20.0), page.now));
    assert_eq!(page.editor.selection(), (0, 11), "kept");
    page.go(Motion::End, false);
    let parts = (&page.document, Page::viewport(), &mut page.fonts);
    assert!(!page.editor.is_selected_at(parts, (20.0, 20.0)), "nothing is selected");
    let parts = (&mut page.document, Page::viewport(), &mut page.fonts);
    assert!(page.editor.context(parts, (11.0, 20.0), page.now));
    assert_eq!(page.editor.selection(), (0, 0), "else the caret goes there");
    let parts = (&mut page.document, Page::viewport(), &mut page.fonts);
    assert!(!page.editor.context(parts, (300.0, 500.0), page.now), "off the fields");
}

#[test]
fn a_finger_takes_either_end_of_the_selection_and_never_empties_it() {
    let mut page = Page::new();
    page.focus("name");
    page.typed("salom dunyo bek");
    let line = page.ends();
    assert_eq!(line.start, line.end, "the caret");
    let y = line.start.center_y();
    assert!(line.field.contains(line.start.x, y) && line.start.height > 12.0);
    // The word in the middle, held.
    page.go(Motion::WordLeft, false);
    page.go(Motion::Left, false);
    let inside = page.ends().start.x;
    page.draw();
    assert!(page.press((inside - 2.0, y), 2));
    assert_eq!(page.editor.selection(), (6, 11));
    let Ends { start, end, .. } = page.ends();
    assert!(start.x < inside && end.x > start.x + 20.0);
    page.editor.take(End::Start);
    assert!(page.finger(true, (0.0, y)));
    assert_eq!(page.editor.selection(), (0, 11));
    assert!(!page.finger(true, (end.x, y)), "not onto its other end");
    assert!(page.finger(true, (390.0, y)), "past it");
    assert_eq!(page.editor.selection(), (11, 15));
    page.editor.take(End::End);
    assert!(page.finger(true, (0.0, y)));
    assert_eq!(page.editor.selection(), (0, 11));
    assert!(page.editor.let_go(page.now) && !page.editor.let_go(page.now));
    assert_eq!(page.editor.selection(), (11, 11));
    assert!(page.finger(false, (start.x, y)));
    assert_eq!(page.editor.selection(), (6, 6), "the caret carried");
}

#[test]
fn a_selections_ends_are_on_their_lines_and_go_with_what_is_scrolled() {
    let mut page = Page::new();
    page.focus("notes");
    page.typed("bir\nikki\nuch\ntoʻrt\nbesh\nolti\nyetti\nsakkiz");
    page.act(Action::SelectAll);
    page.draw();
    let Ends { start, end, field } = page.ends();
    assert!(end.y > start.y + 100.0 && end.bottom() <= field.bottom() + 1.0);
    assert!(start.bottom() < field.y, "its start is scrolled out of sight");
}

impl Page {
    /// What the app was told of the caret since it was last asked.
    fn told(&mut self) -> Vec<String> {
        let events = self.document.take_events().into_iter();
        events.filter(|event| event.kind == "caret").map(|event| event.value).collect()
    }

    /// The field's value and its caret as its app gives them.
    fn given(&mut self, name: &str, value: &str, caret: &str) {
        let id = self.id(name);
        self.document.set_attribute(id, "value", value).unwrap();
        self.document.set_attribute(id, "data-caret", caret).unwrap();
        self.draw();
    }
}

#[test]
fn an_app_that_listens_is_told_where_the_caret_is_once_as_it_goes_elsewhere() {
    let mut page = Page::new();
    let name = page.id("name");
    page.document.listen(name, "caret").unwrap();
    page.focus("name");
    assert_eq!(page.told(), ["0 0"]);
    page.typed("salom dunyo");
    assert_eq!(page.told(), ["11 11"], "with what was typed");
    page.go(Motion::WordLeft, true);
    assert_eq!(page.told(), ["6 11"], "what is selected, its start first");
    page.draw();
    assert!(page.told().is_empty(), "not again while it is there");
    assert!(page.editor.let_go(page.now));
    page.draw();
    assert_eq!(page.told(), ["11 11"]);
    page.focus("notes");
    page.typed("a");
    assert!(page.told().is_empty(), "another field's is its own");
}

#[test]
fn an_app_that_writes_in_the_field_itself_puts_the_caret_after_it() {
    let mut page = Page::new();
    page.focus("name");
    page.typed("salom dunyo");
    page.given("name", "salom 👍 dunyo", "7 7");
    assert_eq!(page.editor.selection(), (7, 7), "and not at the end");
    page.typed("!");
    assert_eq!(page.value("name"), "salom 👍! dunyo");
    page.given("name", "salom 👍! dunyo", "0 5");
    assert_eq!(page.editor.selection(), (0, 5), "a word of it selected");
    page.given("name", "ab", "9");
    assert_eq!(page.editor.selection(), (2, 2), "no further than its end");
    page.focus("notes");
    page.given("name", "ab", "1");
    page.focus("name");
    assert_eq!(page.editor.selection(), (1, 1), "there as it is given the keyboard again");
}

#[test]
fn an_app_that_says_what_it_was_told_does_not_move_a_caret_gone_on_since() {
    let mut page = Page::new();
    let name = page.id("name");
    page.document.listen(name, "caret").unwrap();
    page.focus("name");
    page.typed("salom");
    assert_eq!(page.told(), ["0 0", "5 5"]);
    let field = page.ends().field;
    assert!(page.finger(false, (field.x, field.center_y())));
    page.given("name", "salom", "5 5");
    assert_eq!(page.editor.selection(), (0, 0));
    assert_eq!(page.told(), ["0 0"], "and it is told where it is");
}

#[test]
fn an_emoji_of_several_characters_is_one_to_backspace_and_to_the_arrows() {
    let mut page = Page::new();
    page.focus("name");
    for emoji in ["👍🏽", "❤️", "👨‍👩‍👧", "🇺🇿"] {
        page.typed(&format!("a{emoji}"));
        page.go(Motion::Left, false);
        assert_eq!(page.editor.caret(), 1, "over all of {emoji}");
        page.go(Motion::Right, false);
        page.act(Action::Erase(Erase::Back));
        assert_eq!(page.value("name"), "a", "{emoji}");
        page.act(Action::Erase(Erase::Back));
    }
    page.typed("🇺🇿🇺🇿");
    page.act(Action::Erase(Erase::Back));
    assert_eq!(page.value("name"), "🇺🇿", "one flag of two");
}

#[test]
fn the_arrows_with_shift_stretch_what_is_selected_a_letter_at_a_time() {
    let mut page = Page::new();
    page.focus("name");
    page.typed("salom");
    page.go(Motion::Left, true);
    page.go(Motion::Left, true);
    assert_eq!(page.editor.selection(), (3, 5));
    page.go(Motion::Right, true);
    assert_eq!(page.editor.selection(), (4, 5));
    page.go(Motion::Left, false);
    assert_eq!(page.editor.selection(), (4, 4), "without it, to its end");
}
