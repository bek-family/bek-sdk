//! What a page holds for who cannot see it: its things in the order they are
//! read, each with what it is, what it is called and how it is set, and
//! where on the screen it is, for a screen reader to say and to put its
//! frame round. A thing is what a finger acts on, as a tap finds it: a row
//! of a switch is one thing with its switch, one with a slider or a field
//! too; what is in a row nothing takes a tap of is one thing to read; a tile,
//! a chevron and what else is there for the eye alone is none. While a dialog
//! or a sheet is over the page, what is under it is not there.
//!
//! bek-dom's own list (`Document::accessible`) has the web's roles alone;
//! this one has Bek UI's rows, its icons and what listens for a tap, whatever
//! element it is.

mod naming;
mod places;

use bek_dom::layout::Layout;
use bek_dom::style::Visibility;
use bek_dom::{Document, Element, Node, NodeId, ROOT};

pub use self::places::{bring, nudge, spot, thing_at, visible};
use crate::drag::listens;

/// What a thing is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Button,
    /// On or off.
    Switch,
    /// One of several, of which one is chosen.
    Choice,
    /// A page among those of a bar.
    Tab,
    Slider,
    Field,
    /// What opens a list to choose from.
    Menu,
    Heading,
    Link,
    Picture,
    Progress,
    Text,
}

impl Role {
    /// Whether a tap does something on it.
    #[must_use]
    pub fn takes_tap(self) -> bool {
        !matches!(self, Role::Heading | Role::Picture | Role::Progress | Role::Text)
    }
}

/// A thing on the page.
#[derive(Clone, Debug, PartialEq)]
pub struct Thing {
    /// What a tap on it acts on, and what its box on the screen is.
    pub node: NodeId,
    pub place: NodeId,
    pub role: Role,
    /// What it is called; empty when nothing says.
    pub name: String,
    /// The icon it is drawn as, by its name, when it is called nothing.
    pub icon: Option<String>,
    /// A field's text, never a password's; what is chosen in a menu; how far
    /// a slider is along or what is done of it, in percent, or as the page
    /// says it.
    pub value: Option<String>,
    /// Whether a switch is on.
    pub on: Option<bool>,
    /// Whether it is the one chosen.
    pub chosen: bool,
    pub disabled: bool,
    /// Whether what is typed in it must not be said.
    pub secret: bool,
}

/// The page's things, by its last layout, in the order they are read.
#[must_use]
pub fn things(document: &Document) -> Vec<Thing> {
    let Some(layout) = document.last_layout() else {
        return Vec::new();
    };
    let mut reading = Reading { document, layout, read: Vec::new(), things: Vec::new() };
    reading.read(on_top(document, layout).unwrap_or(ROOT));
    reading.things
}

/// What is over the page and has it wait: a dialog, else a sheet.
fn on_top(document: &Document, layout: &Layout) -> Option<NodeId> {
    let shown = |selector: &str| {
        let found = document.query_all(ROOT, selector).into_iter().rev();
        found.into_iter().find(|id| layout.rect_of(*id).is_some())
    };
    shown("x-dialog, [aria-modal=true]").or_else(|| shown("x-sheet"))
}

/// The page as it is read.
struct Reading<'a> {
    document: &'a Document,
    layout: &'a Layout,
    /// The paragraphs read, by their boxes: several texts may share one.
    read: Vec<usize>,
    things: Vec<Thing>,
}

/// What an element is to who reads the page.
enum Kind {
    /// Nothing: neither it nor what is in it is read.
    Nothing,
    /// What is in it, each on its own.
    Around,
    /// A thing, of what acts and the role of that.
    Thing(NodeId, Role),
}

impl Reading<'_> {
    fn element(&self, id: NodeId) -> Option<&Element> {
        self.document.node(id).and_then(Node::element)
    }

    fn read(&mut self, id: NodeId) {
        let Some(element) = self.element(id) else {
            return self.read_text(id);
        };
        match self.kind_of(id, element) {
            Kind::Nothing => {}
            Kind::Around => self.read_inside(id),
            Kind::Thing(node, role) => {
                let inside = self.inside(id, node);
                let mut thing = self.thing((node, id), role, &inside);
                thing.place = self.boxed(id);
                if role.takes_tap() || !thing.name.is_empty() || role == Role::Progress {
                    self.things.push(thing);
                }
                for each in inside {
                    self.read(each);
                }
            }
        }
    }

    fn read_inside(&mut self, id: NodeId) {
        for child in self.document.children(id) {
            self.read(child);
        }
    }

    /// A paragraph that is in no thing, read as it stands, once.
    fn read_text(&mut self, id: NodeId) {
        let Some(&paragraph) = self.layout.by_text.get(&id) else {
            return;
        };
        let name = self.said_in(paragraph);
        if self.read.contains(&paragraph) || name.is_empty() {
            return;
        }
        self.read.push(paragraph);
        self.things.push(Thing {
            node: id,
            place: id,
            role: Role::Text,
            name,
            icon: None,
            value: None,
            on: None,
            chosen: false,
            disabled: false,
            secret: false,
        });
    }

    /// Whether `element` is not drawn, or said not to be read.
    fn is_hidden(&self, id: NodeId, element: &Element) -> bool {
        element.attr("aria-hidden").is_some_and(|hidden| hidden.trim() == "true")
            || self
                .document
                .computed(id)
                .is_none_or(|style| style.visibility != Visibility::Visible || style.opacity == 0.0)
            || !self.is_laid_out(id)
    }

    /// Whether it has a box, or, as an inline one has none, what is in it.
    fn is_laid_out(&self, id: NodeId) -> bool {
        self.layout.rect_of(id).is_some()
            || self.document.children(id).into_iter().any(|child| self.is_laid_out(child))
    }

    fn kind_of(&self, id: NodeId, element: &Element) -> Kind {
        if self.is_hidden(id, element) {
            return Kind::Nothing;
        }
        if let Some(role) = self.acts_as(id, element) {
            return Kind::Thing(id, role);
        }
        match element.tag.as_str() {
            "x-row" | "x-field" | "x-search" | "label" => match self.controls_in(id).as_slice() {
                [] => Kind::Thing(id, Role::Text),
                [control] => {
                    let role = self.element(*control).and_then(role_of_control);
                    Kind::Thing(*control, role.unwrap_or(Role::Field))
                }
                _ => Kind::Around,
            },
            "x-title" | "x-caption" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                Kind::Thing(id, Role::Heading)
            }
            "span" if self.is_in(id, "x-app-bar") => Kind::Thing(id, Role::Heading),
            "img" => Kind::Thing(id, Role::Picture),
            "progress" => Kind::Thing(id, Role::Progress),
            _ if element.attr("role") == Some("heading") => Kind::Thing(id, Role::Heading),
            _ if element.attr("aria-label").is_some() && self.inside(id, id).is_empty() => {
                Kind::Thing(id, Role::Picture)
            }
            // Drawn, and said by what is beside it.
            "x-icon" => Kind::Nothing,
            _ => Kind::Around,
        }
    }

    /// What it is, if a tap acts on it itself: a control, or what listens
    /// for a tap; not a page or what lies over one, whose tap is outside of
    /// all that is in it.
    fn acts_as(&self, id: NodeId, element: &Element) -> Option<Role> {
        if let Some(role) = role_of_control(element) {
            return Some(role);
        }
        let tag = element.tag.as_str();
        match (element.attr("role"), tag) {
            (_, "button") => return Some(Role::Button),
            (_, "a") if element.attr("href").is_some() => return Some(Role::Link),
            _ => {}
        }
        let taps = ["click", "hold"].iter().any(|kind| listens(self.document, id, kind));
        let holds_pages = matches!(tag, "body" | "main" | "x-page" | "x-dialog" | "x-sheet");
        if !taps || holds_pages || self.rows_in(id) > 1 {
            return None;
        }
        Some(match (element.attr("role"), tag) {
            (Some("switch" | "checkbox"), _) => Role::Switch,
            (Some("radio" | "option"), _) => Role::Choice,
            (Some("tab"), _) | (_, "x-tab" | "x-nav-item") => Role::Tab,
            (Some("link"), _) => Role::Link,
            (Some("slider"), _) => Role::Slider,
            _ => Role::Button,
        })
    }

    /// What has its box: it, or, as an inline one has none, its first text.
    fn boxed(&self, id: NodeId) -> NodeId {
        let has_box = |id: NodeId| self.layout.rect_of(id).is_some();
        let mut left = vec![id];
        while let Some(each) = left.pop() {
            if has_box(each) {
                return each;
            }
            left.extend(self.document.children(each).into_iter().rev());
        }
        id
    }

    /// How many rows are in it: one that has several is a list of them,
    /// whatever it listens for.
    fn rows_in(&self, id: NodeId) -> usize {
        self.tagged_in(id, &["x-row"]).count()
    }

    /// The elements in `id` of one of `tags`, in their order.
    fn tagged_in(&self, id: NodeId, tags: &[&str]) -> impl Iterator<Item = NodeId> {
        let mut left = self.document.children(id);
        left.reverse();
        let next = move || loop {
            let each = left.pop()?;
            left.extend(self.document.children(each).into_iter().rev());
            if self.element(each).is_some_and(|element| tags.contains(&element.tag.as_str())) {
                return Some(each);
            }
        };
        std::iter::from_fn(next)
    }

    fn is_in(&self, id: NodeId, tag: &str) -> bool {
        let around = self.document.parent(id).and_then(|parent| self.element(parent));
        around.is_some_and(|around| around.tag == tag)
    }

    /// The controls of a form in it that show.
    fn controls_in(&self, id: NodeId) -> Vec<NodeId> {
        let controls = self.tagged_in(id, &["input", "textarea", "select"]);
        controls.filter(|control| self.is_laid_out(*control)).collect()
    }

    /// The outermost things within `id` that a tap acts on by themselves,
    /// but `node`, which is `id`'s own.
    fn inside(&self, id: NodeId, node: NodeId) -> Vec<NodeId> {
        let mut found = Vec::new();
        let mut left = self.document.children(id);
        left.reverse();
        while let Some(each) = left.pop() {
            let Some(element) = self.element(each).filter(|_| each != node) else {
                continue;
            };
            if self.is_hidden(each, element) {
                continue;
            }
            if self.acts_as(each, element).is_some() {
                found.push(each);
            } else {
                left.extend(self.document.children(each).into_iter().rev());
            }
        }
        found
    }

    fn thing(&self, (node, place): (NodeId, NodeId), role: Role, inside: &[NodeId]) -> Thing {
        let (name, icon) = self.name_of((node, place), role, inside);
        let element = self.element(node);
        let says = |name: &str| element.is_some_and(|element| says_true(element, name));
        let on = match (role, element) {
            (Role::Switch, Some(element)) if element.is_toggle() => Some(element.checked),
            (Role::Switch, _) => Some(says("aria-checked")),
            _ => None,
        };
        let checked = element.is_some_and(|element| element.is_radio() && element.checked);
        Thing {
            node,
            place,
            role,
            name,
            icon,
            value: self.value_of(node, role),
            on,
            chosen: checked || (on.is_none() && self.is_chosen(place)),
            disabled: self.document.disabled(node) || says("aria-disabled"),
            secret: element.is_some_and(|element| element.input_type() == "password"),
        }
    }

    /// Whether it is said, or drawn, to be the one chosen.
    fn is_chosen(&self, id: NodeId) -> bool {
        self.element(id).is_some_and(|element| {
            ["aria-selected", "aria-checked", "aria-pressed", "aria-current"]
                .iter()
                .any(|name| says_true(element, name))
                || ["selected", "chosen"].iter().any(|class| element.has_class(class))
        })
    }

    fn value_of(&self, node: NodeId, role: Role) -> Option<String> {
        let element = self.element(node)?;
        if let Some(said) = element.attr("aria-valuetext") {
            return Some(said.to_owned());
        }
        let number = |name: &str| element.attr(name).and_then(|value| value.trim().parse().ok());
        let percent = |least: f32, most: f32, now: f32| {
            let along = (now - least) / (most - least).max(f32::EPSILON);
            Some(format!("{}%", (along.clamp(0.0, 1.0) * 100.0).round()))
        };
        match role {
            Role::Slider => {
                let (least, most) = (number("min").unwrap_or(0.0), number("max").unwrap_or(100.0));
                let now = element.value.trim().parse().ok().or_else(|| number("aria-valuenow"));
                percent(least, most, now.unwrap_or(least))
            }
            Role::Progress => percent(0.0, number("max").unwrap_or(1.0), number("value")?),
            Role::Field if element.input_type() != "password" => Some(element.value.clone()),
            Role::Menu => {
                let options = self.document.options(node);
                options.get(self.document.selected(node)).map(|(_, words)| words.clone())
            }
            _ => None,
        }
    }
}

/// What a form's control is.
fn role_of_control(element: &Element) -> Option<Role> {
    if element.is_checkbox() {
        Some(Role::Switch)
    } else if element.is_radio() {
        Some(Role::Choice)
    } else if element.is_select() {
        Some(Role::Menu)
    } else if element.is_field() {
        Some(if element.input_type() == "range" { Role::Slider } else { Role::Field })
    } else {
        None
    }
}

fn says_true(element: &Element, name: &str) -> bool {
    element.attr(name).is_some_and(|value| value.trim() == "true")
}

#[cfg(test)]
mod tests;
