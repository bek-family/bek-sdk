//! An example app: a note opened from a file the person picks, edited, and
//! saved where they pick — anywhere their device keeps files, in its own
//! picker (`pick`), which asks the manifest for nothing. Its page and its
//! look are its own files (`ui/`), its words its translations (`i18n/`).

use std::cell::RefCell;

use bek_sdk::Guest;
use bek_sdk::bek::host::dom::{self, Event};
use bek_sdk::bek::phone::pick::{self, Picked};
use bek_sdk::i18n::{t, t_with};

/// The types of file it opens.
const TYPES: [&str; 3] = ["text/plain", ".txt", ".md"];
/// The name a note is saved under until it has one.
const UNNAMED: &str = "note.txt";

/// What the app keeps between updates: its page's parts, the file's name,
/// and the picker it waits for.
struct Notepad {
    open: u32,
    save: u32,
    status: u32,
    text: u32,
    name: Option<String>,
    picking: Option<u32>,
}

thread_local! {
    static NOTEPAD: RefCell<Option<Notepad>> = const { RefCell::new(None) };
}

struct App;

impl Guest for App {
    fn init() {
        let root = dom::root();
        dom::add_stylesheet(&bek_sdk::resource("ui/style.css").unwrap_or_default());
        let _ = dom::set_markup(root, &bek_sdk::resource("ui/main.html").unwrap_or_default());
        bek_sdk::i18n::translate(root);
        let (open, save) = (first(root, ".open"), first(root, ".save"));
        dom::listen(open, "click");
        dom::listen(save, "click");
        let (status, text) = (first(root, ".status"), first(root, ".text"));
        let notepad = Notepad { open, save, status, text, name: None, picking: None };
        NOTEPAD.with_borrow_mut(|kept| *kept = Some(notepad));
    }

    fn update() {
        let events = dom::events();
        NOTEPAD.with_borrow_mut(|notepad| {
            if let Some(notepad) = notepad {
                events.iter().for_each(|event| notepad.answer(event));
                notepad.picked();
            }
        });
    }
}

impl Notepad {
    /// Open or Save as tapped: the device's picker opened.
    fn answer(&mut self, event: &Event) {
        if event.kind != "click" || self.picking.is_some() {
            return;
        }
        let id = if event.current == self.open {
            pick::open(&TYPES.map(str::to_owned))
        } else if event.current == self.save {
            let name = self.name.as_deref().unwrap_or(UNNAMED);
            pick::save(name, dom::value(self.text).as_bytes())
        } else {
            return;
        };
        if id == 0 {
            dom::set_text(self.status, &t("notepad-no-picker"));
        } else {
            self.picking = Some(id);
        }
    }

    /// What became of the picker it waits for, once the person has picked.
    fn picked(&mut self) {
        let Some(answer) = self.picking.and_then(pick::answer) else {
            return;
        };
        self.picking = None;
        let status = match answer {
            Picked::Opened(file) => {
                dom::set_attribute(self.text, "value", &String::from_utf8_lossy(&file.data));
                let shown = t_with("notepad-opened", &[("name", file.name.as_str().into())]);
                self.name = Some(file.name);
                shown
            }
            Picked::Saved(name) => {
                let shown = t_with("notepad-saved", &[("name", name.as_str().into())]);
                self.name = Some(name);
                shown
            }
            Picked::Cancelled => t("notepad-cancelled"),
            Picked::Failed(why) => t_with("notepad-failed", &[("why", why.into())]),
        };
        dom::set_text(self.status, &status);
    }
}

/// The first element under `scope` the selector matches.
fn first(scope: u32, selector: &str) -> u32 {
    dom::query_all(scope, selector).first().copied().unwrap_or(scope)
}

bek_sdk::export!(App);
