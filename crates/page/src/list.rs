//! What a page draws, in the order it is drawn: which of it is otherwise than
//! it was, and where that is seen.

use std::ops::Range;

use bek_dom::paint::Item;
use bek_dom::{Document, NodeId};
use render::Rect;

use crate::bounds::bounds;
use crate::layers::has_field;
use crate::painter::fitted;
use crate::{Images, Viewport};

/// Scrolled further than any page is: to its end, which drawing finds.
const END: f32 = 1.0e7;

/// Where a picture of a page's is on the canvas: all of it, and what of it is
/// seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub picture: Rect,
    pub within: Rect,
}

/// What a page draws, and how far each of it reaches on the canvas.
pub struct List {
    pub items: Vec<Item>,
    pub reach: Vec<Rect>,
    /// Which of the pictures it shows by its handles each of them has.
    turns: Vec<u64>,
}

impl List {
    /// What `document` draws, scrolled by whole pixels of the screen, so
    /// that what scrolls can be moved as it is drawn.
    pub fn of(document: &mut Document, viewport: Viewport, images: &Images) -> Self {
        let (exact, scale) = (document.scroll.clone(), viewport.factor());
        let whole = |at: f32| if at < END { (at * scale).round() / scale } else { at };
        for (x, y) in document.scroll.values_mut() {
            (*x, *y) = (whole(*x), whole(*y));
        }
        let items = document.display_list();
        document.scroll = exact;
        let reach = items.iter().map(|item| bounds(item, viewport)).collect();
        let turns = items.iter().map(|item| images.turn_of(item)).collect();
        Self { items, reach, turns }
    }

    /// Whether its `index`th thing shows the pictures that the `at`th of
    /// `other` does.
    pub fn shows_as(&self, index: usize, other: &Self, at: usize) -> bool {
        self.turns.get(index) == other.turns.get(at)
    }

    /// Whether its `index`th thing is as the `at`th of `other`.
    pub fn is_as(&self, index: usize, other: &Self, at: usize) -> bool {
        self.shows_as(index, other, at) && self.items.get(index) == other.items.get(at)
    }

    /// The handles of the pictures it shows any of in `rect`.
    pub fn pictures(&self, rect: Rect) -> Vec<u32> {
        fn of(items: &[Item], out: &mut Vec<u32>) {
            for item in items {
                match item {
                    Item::Image { handle, .. } => out.push(*handle),
                    Item::Layer { items, .. } => of(items, out),
                    _ => {}
                }
            }
        }
        let mut pictures = Vec::new();
        for (item, reach) in self.all() {
            if !reach.intersection(&rect).is_empty() {
                of(std::slice::from_ref(item), &mut pictures);
            }
        }
        pictures
    }

    /// Where the picture `handle` is, if it is seen as it is: whole and in no
    /// layer, which moves it or fades it.
    pub fn place_of(&self, handle: u32, viewport: Viewport, images: &Images) -> Option<Placed> {
        let shows = |item: &Item| {
            matches!(item, Item::Image { handle: its, opacity, .. }
                if *its == handle && *opacity >= 1.0)
        };
        let index = self.items.iter().position(shows)?;
        let Item::Image { rect, fit, .. } = &self.items[index] else {
            return None;
        };
        let whole = viewport.place(rect);
        let clips = self.open(index).into_iter().filter_map(|open| match &self.items[open] {
            Item::Clip(rect) => Some(viewport.place(rect)),
            _ => None,
        });
        let within =
            clips.fold(whole.intersection(&viewport.rect), |all, clip| all.intersection(&clip));
        let picture = fitted(whole, images.size(handle)?, *fit);
        (!within.is_empty()).then_some(Placed { picture, within })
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
        let most = self.items.len().min(other.items.len());
        let some = layered(self) || layered(other);
        some.then(|| (0..most).find(|at| !self.is_as(*at, other, *at))).flatten()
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
