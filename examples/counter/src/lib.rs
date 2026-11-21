//! An example app: a title, a count and a button that adds one to it. Its
//! page and its look are its own files (`ui/`), its words its translations
//! (`i18n/`), which its package carries.

use std::cell::RefCell;

use bek_sdk::Guest;
use bek_sdk::bek::host::dom::{self, Event};

/// What the app keeps between updates.
struct Counter {
    count: u32,
    shown: u32,
    add: u32,
}

thread_local! {
    static COUNTER: RefCell<Option<Counter>> = const { RefCell::new(None) };
}

struct App;

impl Guest for App {
    fn init() {
        let root = dom::root();
        dom::add_stylesheet(&bek_sdk::resource("ui/style.css").unwrap_or_default());
        let _ = dom::set_markup(root, &bek_sdk::resource("ui/main.html").unwrap_or_default());
        bek_sdk::i18n::translate(root);
        let shown = first(root, ".count");
        let add = first(root, ".add");
        dom::listen(add, "click");
        COUNTER.with_borrow_mut(|counter| *counter = Some(Counter { count: 0, shown, add }));
    }

    fn update() {
        let events = dom::events();
        COUNTER.with_borrow_mut(|counter| {
            if let Some(counter) = counter {
                events.iter().for_each(|event| counter.answer(event));
            }
        });
    }
}

impl Counter {
    fn answer(&mut self, event: &Event) {
        if event.kind == "click" && event.current == self.add {
            self.count += 1;
            dom::set_text(self.shown, &self.count.to_string());
        }
    }
}

/// The first element under `scope` the selector matches.
fn first(scope: u32, selector: &str) -> u32 {
    dom::query_all(scope, selector).first().copied().unwrap_or(scope)
}

bek_sdk::export!(App);
