//! The caret between a field and its app, for one that writes in the field
//! itself: an emoji of its own panel, a name completed. The app is told
//! where the caret is and what is selected as that changes (`caret`), and
//! says where it is to be (`data-caret`), both as `from to`, in characters
//! before them, twice the same with nothing selected.

use std::time::Instant;

use bek_dom::{Document, NodeId};

use super::Editor;

/// What an app was last told of the caret, and what it last asked.
#[derive(Clone, Debug, Default)]
pub(super) struct Told {
    /// Of which field, and where in it.
    told: Option<(NodeId, (usize, usize))>,
    asked: Option<(usize, usize)>,
}

impl Editor {
    /// The app of the field in focus told where its caret is, if it is
    /// elsewhere than it was told last, and it listens.
    pub fn tell(&mut self, document: &mut Document) {
        let now = self.field.map(|field| (field, self.selection()));
        if let Some((field, (from, to))) = now.filter(|now| self.told.told != Some(*now)) {
            document.dispatch("caret", field, &format!("{from} {to}"), 0.0, 0.0);
            self.told.told = now;
        }
    }

    /// The caret put where the app asks for it to be, in a field newly in
    /// focus (`anew`), one whose value it changed, or as it asks otherwise
    /// than before. Whether it asks. What it says after what it was told
    /// last moves nothing: the person may have gone on since.
    pub(super) fn put_as_asked(&mut self, document: &Document, anew: bool, now: Instant) -> bool {
        let Some(field) = self.field else {
            return false;
        };
        let said = document.get_attribute(field, "data-caret");
        let asked = said.as_deref().and_then(place_of);
        let before = std::mem::replace(&mut self.told.asked, asked);
        let Some((from, to)) = asked else {
            return false;
        };
        if anew || (before != asked && self.told.told != Some((field, (from, to)))) {
            let length = self.length();
            (self.anchor, self.caret) = (from.min(length), to.min(length));
            (self.moved, self.told.told) = (now, Some((field, (from, to))));
        }
        true
    }
}

/// The two places `said` is, or the one: "3 5", "3".
fn place_of(said: &str) -> Option<(usize, usize)> {
    let mut places = said.split_whitespace().map(|place| place.parse::<usize>().ok());
    let from = places.next()??;
    let to = places.next().unwrap_or(Some(from))?;
    Some((from.min(to), from.max(to)))
}
