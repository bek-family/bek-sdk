//! A page as far as what moves on it, a sheet that rises, a menu that grows,
//! kept while that does: what is under it is drawn once, and not again as it
//! moves.

use std::iter::repeat_n;

use bek_dom::paint::Item;
use render::{Canvas, Color, Ground, Rect};

use crate::list::List;
use crate::painter::Painter;
use crate::places::area;

/// How much of the page is drawn for what is under a thing to be kept the
/// first time that changes: about all of it is drawn then as it is.
const MOST: f32 = 0.5;

/// The page as far as a thing that is another each time, a sheet that
/// rises, a menu that grows: drawn once, and not again as that moves over it.
pub struct Under {
    /// How many of the page's things, from the first, are in it.
    count: usize,
    /// The page so far; none the first time that thing changed, which may
    /// have been the only one.
    canvas: Option<Ground>,
}

impl Painter<'_> {
    /// `places` of `list` drawn, over `ground`: what is under a thing that
    /// goes on changing, the `first` that did now, is `under`, and is not
    /// drawn again; what is to be kept so for the next time.
    pub fn places(
        &mut self,
        list: &List,
        places: &[Rect],
        (under, first, ground): (Option<Under>, Option<usize>, Color),
    ) -> Option<Under> {
        let drawn = places.iter().map(area).sum::<f32>();
        let most = drawn > area(&self.canvas.bounds()) * MOST;
        let under = first.and_then(|first| {
            let under = under.filter(|under| first >= under.count);
            self.under(under, (list, first), (ground, most))
        });
        for place in places {
            self.canvas.push_clip(*place);
            self.page(list, under.as_ref(), (*place, ground));
            self.canvas.pop_clip();
        }
        under.filter(|_| first.is_some_and(|first| list.has_layer(first)))
    }

    /// What is under the `first` of the page's things that changed, when that
    /// is one that goes on changing: as it was, or drawn now.
    fn under(
        &mut self,
        was: Option<Under>,
        (list, first): (&List, usize),
        (ground, most): (Color, bool),
    ) -> Option<Under> {
        let layer = list.has_layer(first);
        match was {
            Some(Under { canvas: Some(_), .. }) => return was,
            _ if layer && most => {}
            Some(_) if layer => {}
            _ => return layer.then_some(Under { count: first, canvas: None }),
        }
        let mut canvas = Canvas::new(self.canvas.width(), self.canvas.height());
        canvas.clear(ground);
        let open = list.open(first).len();
        let ends = (Item::Unclip, self.canvas.bounds());
        let mut painter = Painter {
            canvas: &mut canvas,
            fonts: self.fonts,
            images: self.images,
            layers: self.layers,
            origin: self.origin,
            scale: self.scale,
            editor: None,
            under: None,
            waiting: Vec::new(),
        };
        painter.items(list.all().take(first).chain(repeat_n((&ends.0, &ends.1), open)));
        Some(Under { count: first, canvas: Some(Ground::new(canvas)) })
    }

    /// The page drawn in `place`, over what of it is kept under the rest.
    fn page(&mut self, list: &List, under: Option<&Under>, (place, ground): (Rect, Color)) {
        let kept = under.and_then(|under| Some((under.count, under.canvas.as_ref()?)));
        let cells = self.canvas.cells(place);
        let Some((count, canvas)) = kept else {
            self.canvas.wipe(cells, ground);
            self.items(list.all());
            return;
        };
        let open = list.open(count);
        let open = open.iter().map(|index| (&list.items[*index], &list.reach[*index]));
        let mut painter = Painter {
            canvas: self.canvas,
            fonts: self.fonts,
            images: self.images,
            layers: self.layers,
            origin: self.origin,
            scale: self.scale,
            editor: self.editor.as_mut().map(|(editor, now)| (&mut **editor, *now)),
            under: Some((canvas, cells)),
            waiting: Vec::new(),
        };
        painter.items(open.chain(list.all().skip(count)));
        // The field in focus has its caret, which is not kept.
        let field = self.editor.as_ref().and_then(|(editor, _)| editor.field());
        for (_, reach) in list.fields(field).filter(|(index, _)| *index < count) {
            self.canvas.push_clip(reach);
            self.canvas.fill(reach, 0.0, ground);
            self.items(list.all());
            self.canvas.pop_clip();
        }
    }
}
