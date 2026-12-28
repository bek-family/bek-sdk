//! What a page draws, in the order it is drawn: which of it is otherwise than
//! it was, and where that is seen.

use std::ops::Range;

use bek_dom::paint::Item;
use bek_dom::{Document, NodeId};
use render::Rect;

use crate::Viewport;
use crate::bounds::bounds;
use crate::layers::has_field;

/// Scrolled further than any page is: to its end, which drawing finds.
const END: f32 = 1.0e7;

/// What a page draws, and how far each of it reaches on the canvas.
pub struct List {
    pub items: Vec<Item>,
    pub reach: Vec<Rect>,
}

impl List {
    /// What `document` draws, scrolled by whole pixels of the screen, so
    /// that what scrolls can be moved as it is drawn.
    pub fn of(document: &mut Document, viewport: Viewport) -> Self {
        let (exact, scale) = (document.scroll.clone(), viewport.factor());
        let whole = |at: f32| if at < END { (at * scale).round() / scale } else { at };
        for (x, y) in document.scroll.values_mut() {
            (*x, *y) = (whole(*x), whole(*y));
        }
        let items = document.display_list();
        document.scroll = exact;
        let reach = items.iter().map(|item| bounds(item, viewport)).collect();
        Self { items, reach }
    }

    /// All of it, each with how far it reaches.
    pub fn all(&self) -> impl Iterator<Item = (&Item, &Rect)> {
        self.items.iter().zip(&self.reach)
    }

    /// Whether its `index`th thing is a layer.
    pub fn has_layer(&self, index: usize) -> bool {
        matches!(self.items.get(index), Some(Item::Layer { .. }))
    }

    /// Which of its things `field` is, if it is one, or the layer it is in;
    /// and how far that reaches.
    pub fn fields(&self, field: Option<NodeId>) -> impl Iterator<Item = (usize, Rect)> {
        let is_it = move |item: &Item| {
            field.is_some_and(|field| has_field(std::slice::from_ref(item), field))
        };
        let all = self.all().enumerate();
        all.filter(move |(_, (item, _))| is_it(item)).map(|(index, (_, reach))| (index, *reach))
    }

    /// The first of its things that `other` has otherwise, when one of them
    /// has a layer: of no use else.
    pub fn first_unlike(&self, other: &Self) -> Option<usize> {
        let layered =
            |list: &Self| list.items.iter().any(|item| matches!(item, Item::Layer { .. }));
        let pairs = || self.items.iter().zip(&other.items);
        let some = layered(self) || layered(other);
        some.then(|| pairs().position(|(was, is)| was != is)).flatten()
    }

    /// What is seen of each of its things in `range`; none when a clip begins
    /// in it and does not end there, or the other way round.
    pub fn seen(&self, range: Range<usize>, viewport: Viewport) -> Option<Vec<Rect>> {
        let open = self.open(range.start).last().map(|index| &self.items[*index]);
        let clip = |item: &Item| match item {
            Item::Clip(rect) => Some(viewport.place(rect)),
            _ => None,
        };
        let mut clips = vec![open.and_then(clip).unwrap_or(viewport.rect)];
        let mut seen = Vec::new();
        for (item, reach) in self.all().take(range.end).skip(range.start) {
            match item {
                Item::Clip(_) => clips.extend(clip(item)),
                Item::Unclip => _ = clips.pop(),
                _ => seen.push(reach.intersection(clips.last()?)),
            }
        }
        seen.retain(|place| !place.is_empty());
        (clips.len() == 1).then_some(seen)
    }

    /// Which of its things are the clips in force before its `count`th.
    pub fn open(&self, count: usize) -> Vec<usize> {
        let mut open = Vec::new();
        for (index, item) in self.items.iter().enumerate().take(count) {
            match item {
                Item::Clip(_) => open.push(index),
                Item::Unclip => _ = open.pop(),
                _ => {}
            }
        }
        open
    }
}
