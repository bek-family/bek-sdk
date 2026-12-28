//! What an app says at a glance (`glance`): the words of the widget a person
//! may put on their home screen. The app only says them; how the widget
//! looks, and whether there is one, is the embedder's, which keeps the last
//! it said and shows it while the app does not run.

use crate::bindings::bek::phone::glance as wit;
use crate::state::AppState;

/// The most of one of its words, in bytes, and of its lines: a widget has
/// room for no more.
const MAX_WORDS: usize = 120;
const MAX_LINES: usize = 4;

/// An app's widget: a name for what it says, the value in large, a line
/// under it, how much of a whole that is, in percent, and what is next.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Glance {
    pub title: String,
    pub value: String,
    pub detail: String,
    pub progress: Option<u8>,
    pub lines: Vec<GlanceLine>,
}

/// What an app asked of its widget: its words now, or none any more.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GlanceAsk {
    Show(Glance),
    Clear,
}

/// One of what is next: when, and what.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GlanceLine {
    pub at: String,
    pub text: String,
}

impl From<wit::Card> for Glance {
    fn from(card: wit::Card) -> Self {
        let line = |line: wit::Line| GlanceLine { at: cut(line.at), text: cut(line.text) };
        Self {
            title: cut(card.title),
            value: cut(card.value),
            detail: cut(card.detail),
            progress: card.progress.map(|percent| percent.min(100)),
            lines: card.lines.into_iter().take(MAX_LINES).map(line).collect(),
        }
    }
}

/// `words` cut to what a widget has room for, at a character's edge.
fn cut(mut words: String) -> String {
    words.truncate(words.floor_char_boundary(MAX_WORDS));
    words
}

impl wit::Host for AppState {
    fn show(&mut self, card: wit::Card) -> wasmtime::Result<()> {
        self.requests.glance = Some(GlanceAsk::Show(card.into()));
        Ok(())
    }

    fn clear(&mut self) -> wasmtime::Result<()> {
        self.requests.glance = Some(GlanceAsk::Clear);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calls::tests::state;

    #[test]
    fn the_last_an_app_said_of_itself_is_taken_cut_to_a_widget_s_room() {
        let mut app = state(&[]);
        assert_eq!(app.requests.glance, None, "it said nothing");
        let line = wit::Line { at: "18:00".to_owned(), text: "Matematika".to_owned() };
        let card = wit::Card {
            title: "Vazifalar".to_owned(),
            value: "ʻ".repeat(MAX_WORDS),
            detail: String::new(),
            progress: Some(200),
            lines: vec![line; MAX_LINES + 1],
        };
        wit::Host::show(&mut app, card).unwrap();
        let Some(GlanceAsk::Show(said)) = app.requests.glance.take() else {
            panic!("its words");
        };
        assert_eq!((said.value.len(), said.progress), (MAX_WORDS, Some(100)));
        assert_eq!((said.lines.len(), said.lines[0].at.as_str()), (MAX_LINES, "18:00"));
        wit::Host::clear(&mut app).unwrap();
        assert_eq!(app.requests.glance, Some(GlanceAsk::Clear), "taken away");
    }
}
