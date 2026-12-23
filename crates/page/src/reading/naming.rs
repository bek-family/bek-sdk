//! What a thing is called: what the page says for a screen reader, else its
//! words, but for those of the things in it; else its label, its title, or
//! what an empty field asks for; else its icon's name.

use bek_dom::NodeId;
use bek_dom::layout::Content;

use super::{Reading, Role};

impl Reading<'_> {
    /// What the thing of `role` that acts by `node` and has the box of
    /// `place` is called, without the things `inside` it; and, when nothing
    /// is, its icon's name.
    pub(super) fn name_of(
        &self,
        (node, place): (NodeId, NodeId),
        role: Role,
        inside: &[NodeId],
    ) -> (String, Option<String>) {
        let given = self.labelled(node).or_else(|| self.labelled(place));
        let label = || match role {
            Role::Slider | Role::Field | Role::Menu | Role::Switch | Role::Choice => {
                self.label_of(node, place)
            }
            _ => None,
        };
        let mut words = Words { inside, node, icon: None, read: Vec::new(), said: Vec::new() };
        self.collect(place, &mut words);
        // A link in a text has no box of its own: that text's is all of it.
        let own = match self.layout.by_node.get(&place) {
            Some(_) => joined(&words.said),
            None => tidy(&self.document.text_content(place)),
        };
        let named = given
            .or_else(label)
            .or(Some(own).filter(|own| !own.is_empty()))
            .or_else(|| self.attribute(place, "alt"))
            .or_else(|| self.attribute(node, "title"))
            .or_else(|| self.attribute(node, "placeholder"));
        match named {
            Some(name) => (name, None),
            None => (String::new(), words.icon),
        }
    }

    fn attribute(&self, id: NodeId, name: &str) -> Option<String> {
        let said = self.element(id)?.attr(name)?;
        Some(tidy(said)).filter(|said| !said.is_empty())
    }

    /// Its name for a screen reader, as the page gives it.
    fn labelled(&self, id: NodeId) -> Option<String> {
        self.attribute(id, "aria-label").or_else(|| {
            let named = self.attribute(id, "aria-labelledby")?;
            let named = named.split(' ').filter_map(|id| self.document.element_by_id(id));
            let said = named.map(|id| tidy(&self.document.text_content(id)));
            Some(joined(&said.collect::<Vec<_>>())).filter(|said| !said.is_empty())
        })
    }

    /// The label of a control: the one for it, or the title of what is
    /// around it, for a slider and a field; a switch's row says more.
    fn label_of(&self, node: NodeId, place: NodeId) -> Option<String> {
        let said = |id: NodeId| {
            Some(tidy(&self.document.text_content(id))).filter(|said| !said.is_empty())
        };
        if let Some(id) = self.element(node)?.attr("id") {
            let mut labels = self.tagged_in(bek_dom::ROOT, &["label"]);
            let is_its = |label: &NodeId| {
                self.element(*label).and_then(|label| label.attr("for")) == Some(id)
            };
            if let Some(label) = labels.find(is_its) {
                return said(label);
            }
        }
        if self.element(node)?.is_toggle() {
            return (place == node).then(|| self.title_around(node)).flatten();
        }
        let title = self.tagged_in(place, &["label", "b"]).next();
        title.and_then(said).or_else(|| self.title_around(node))
    }

    /// The first bold or label of the nearest row or field around `id`.
    fn title_around(&self, id: NodeId) -> Option<String> {
        let mut around = self.document.parent(id);
        while let Some(each) = around {
            let tag = self.element(each).map(|element| element.tag.as_str());
            if matches!(tag, Some("x-row" | "x-field" | "label" | "x-text")) {
                let title = self.tagged_in(each, &["label", "b"]).next();
                let title = title.map(|title| tidy(&self.document.text_content(title)));
                if title.as_ref().is_some_and(|title| !title.is_empty()) {
                    return title;
                }
            }
            around = self.document.parent(each);
        }
        None
    }

    /// The words of `id`, in the order they are read, added to `words`: not
    /// those of its own things, nor what is there for the eye.
    fn collect(&self, id: NodeId, words: &mut Words<'_>) {
        let Some(element) = self.element(id) else {
            return self.collect_text(id, words);
        };
        let is_other = words.inside.contains(&id)
            || (id == words.node
                && (element.is_field() || element.is_toggle() || element.is_select()));
        if is_other || self.is_hidden(id, element) {
            return;
        }
        if element.tag == "x-icon" {
            words.icon.get_or_insert_with(|| tidy(&self.document.text_content(id)));
            words.said.extend(self.labelled(id));
            return;
        }
        if let Some(label) = self.labelled(id).or_else(|| self.attribute(id, "alt")) {
            return words.said.push(label);
        }
        // A person's initials, beside their name.
        if element.tag == "x-avatar" {
            return;
        }
        for child in self.document.children(id) {
            self.collect(child, words);
        }
    }

    fn collect_text(&self, id: NodeId, words: &mut Words<'_>) {
        let Some(&paragraph) = self.layout.by_text.get(&id) else {
            return;
        };
        let said = self.said_in(paragraph);
        if !said.is_empty() && !words.read.contains(&paragraph) {
            words.read.push(paragraph);
            words.said.push(said);
        }
    }

    /// What the paragraph of a box says.
    pub(super) fn said_in(&self, paragraph: usize) -> String {
        match self.layout.boxes.get(paragraph).map(|placed| &placed.content) {
            Some(Content::Text(paragraph)) => tidy(&paragraph.text()),
            _ => String::new(),
        }
    }
}

/// The words of a thing as they are found: without those of the things
/// `inside` it, nor of its own control, `node`.
struct Words<'a> {
    inside: &'a [NodeId],
    node: NodeId,
    /// The first icon's name.
    icon: Option<String>,
    /// The paragraphs read, by their boxes.
    read: Vec<usize>,
    said: Vec<String>,
}

/// `text` with one space between its words.
fn tidy(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What is said one after another, with a breath between where a sentence
/// has not ended.
fn joined(said: &[String]) -> String {
    let mut all = String::new();
    for each in said {
        if !all.is_empty() {
            all.push_str(if all.ends_with(['.', ',', ':', '!', '?', ';', '…']) {
                " "
            } else {
                ", "
            });
        }
        all.push_str(each);
    }
    all
}
