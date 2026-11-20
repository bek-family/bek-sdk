//! Bek UI's gallery: each of the system's components as an app uses it,
//! in a page of tabs, to look at in light and dark. Its tabs, chips and
//! navigation choose; its buttons open a dialog, a sheet and a snackbar;
//! its floating button shows the snackbar too.

use std::cell::RefCell;

use bek_sdk::Guest;
use bek_sdk::bek::host::dom::{self, Event};

/// The page's look, and the page.
const STYLE: &str = include_str!("../ui/style.css");
const PAGE: &str = include_str!("../ui/main.html");

/// The elements the gallery answers.
struct Gallery {
    tabs: Vec<u32>,
    chips: Vec<u32>,
    nav: Vec<u32>,
    dialog: u32,
    sheet: u32,
    snackbar: u32,
    openers: [(u32, u32); 3],
    fab: u32,
    closers: Vec<u32>,
}

thread_local! {
    static GALLERY: RefCell<Option<Gallery>> = const { RefCell::new(None) };
}

struct App;

impl Guest for App {
    fn init() {
        let root = dom::root();
        dom::add_stylesheet(STYLE);
        let _ = dom::set_markup(root, PAGE);
        let gallery = Gallery::find(root);
        gallery.listen();
        GALLERY.with_borrow_mut(|state| *state = Some(gallery));
    }

    fn update() {
        let events = dom::events();
        GALLERY.with_borrow(|state| {
            if let Some(gallery) = state {
                events.iter().for_each(|event| gallery.answer(event));
            }
        });
    }
}

/// The element `selector` names under `scope`; the scope itself if none.
fn one(scope: u32, selector: &str) -> u32 {
    dom::query_all(scope, selector).first().copied().unwrap_or(scope)
}

impl Gallery {
    fn find(root: u32) -> Self {
        let (dialog, sheet, snackbar) = (one(root, "#dialog"), one(root, "#sheet"), one(root, "#snackbar"));
        Self {
            tabs: dom::query_all(root, "x-tab"),
            chips: dom::query_all(root, "x-chip"),
            nav: dom::query_all(root, "x-nav-item"),
            dialog,
            sheet,
            snackbar,
            openers: [
                (one(root, "#open-dialog"), dialog),
                (one(root, "#open-sheet"), sheet),
                (one(root, "#show-snackbar"), snackbar),
            ],
            fab: one(root, "#fab"),
            closers: dom::query_all(root, ".close"),
        }
    }

    fn listen(&self) {
        let openers = self.openers.iter().map(|(button, _)| button);
        let all = self.tabs.iter().chain(&self.chips).chain(&self.nav).chain(openers).chain(&self.closers);
        for element in all.chain([&self.fab]) {
            dom::listen(*element, "click");
        }
    }

    /// A tap answered: a tab, a chip or a navigation item chosen; a
    /// dialog, a sheet or a snackbar opened or shut.
    fn answer(&self, event: &Event) {
        let target = event.current;
        if self.tabs.contains(&target) {
            self.choose_tab(target);
        } else if self.chips.contains(&target) {
            let on = dom::get_attribute(target, "class").is_some_and(|class| class.contains("selected"));
            dom::toggle_class(target, "selected", !on);
        } else if self.nav.contains(&target) {
            choose_one(&self.nav, target);
        } else if let Some((_, shown)) = self.openers.iter().find(|(button, _)| *button == target) {
            dom::remove_attribute(*shown, "hidden");
        } else if target == self.fab {
            dom::remove_attribute(self.snackbar, "hidden");
        } else if self.closers.contains(&target) {
            for shut in [self.dialog, self.sheet, self.snackbar] {
                dom::set_attribute(shut, "hidden", "");
            }
        }
    }

    /// `tab` chosen: it is selected, and its page shown, the others hidden.
    fn choose_tab(&self, tab: u32) {
        choose_one(&self.tabs, tab);
        let shown = dom::get_attribute(tab, "data-page").unwrap_or_default();
        for page in dom::query_all(dom::root(), "section.page") {
            let id = dom::get_attribute(page, "id").unwrap_or_default();
            dom::toggle_class(page, "hidden", id != shown);
        }
    }
}

/// `chosen` the one of `all` selected.
fn choose_one(all: &[u32], chosen: u32) {
    for each in all {
        dom::toggle_class(*each, "selected", *each == chosen);
    }
}

bek_sdk::export!(App);
