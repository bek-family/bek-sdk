//! A page drawn again where it was drawn last, only where it changed. Most
//! frames of a page are the one before it with a little changed: scrolled a
//! few pixels, a letter typed, a button pressed. What it draws is compared
//! with what it drew last, item by item; what scrolled is moved on the
//! canvas as it is, and only what came into view, and what is otherwise
//! than it was, is drawn. So a page scrolls at a screen's own rate, however
//! much is on it.

use std::time::Instant;

use bek_dom::paint::Item;
use bek_dom::{Document, NodeId};
use render::{Canvas, Cells, Color, Fonts, Rect, Roll};

use crate::bounds::moved_by;
use crate::layers::Layers;
use crate::list::List;
use crate::painter::Painter;
use crate::places::{area, gathered};
use crate::under::Under;
use crate::{Editor, Images, Viewport, lay_out};

/// How much of the page may have changed for drawing only that to be worth
/// it.
const WORTH: f32 = 0.7;
/// How far from whole pixels a move may be, as far as its numbers are
/// rounded.
const WHOLE: f32 = 0.03;
/// How much of it must be drawn anew each time for what is under that to be
/// worth keeping.
const WIDE: f32 = 0.1;
/// What a page drew last, to draw only what changes of it.
#[derive(Default)]
pub struct Drawn {
    last: Option<Last>,
    /// What it draws on canvases of their own.
    layers: Layers,
    /// What is under a thing that moves from one drawing to the next.
    under: Option<Under>,
    /// How large the text was drawn as the page was last laid out: drawn
    /// otherwise now, it is laid out again.
    text: Option<f32>,
    /// Whether another keeps the page as it was drawn, the canvas only what
    /// is drawn now ([`Drawn::kept_elsewhere`]).
    elsewhere: bool,
}

/// What drawing a page again changed: what moved as it was, and then where
/// the canvas holds it anew.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Change {
    pub moved: Option<(Cells, (i32, i32))>,
    pub places: Vec<Cells>,
}

impl Change {
    /// It made in `roll` too, which keeps the page that `canvas` was given
    /// only what is new of.
    pub fn keep(&self, roll: &mut Roll, canvas: &mut Canvas) {
        if let Some((area, by)) = self.moved {
            roll.shift(area, by);
        }
        if self.moved.is_none() && self.places == [canvas.cells(canvas.bounds())] {
            return roll.take_all(canvas);
        }
        for place in &self.places {
            roll.take(canvas, *place);
        }
    }

    /// All of `canvas`, anew.
    #[must_use]
    pub fn whole(canvas: &Canvas) -> Self {
        Self { moved: None, places: vec![canvas.cells(canvas.bounds())] }
    }
}

struct Last {
    /// What the canvas it drew on was left as.
    stamp: u64,
    look: Look,
    list: List,
    /// The field that was drawn with the caret in it.
    field: Option<NodeId>,
}

/// What all of a page is drawn by: another, and it is drawn whole.
#[derive(Clone, Copy, PartialEq)]
struct Look {
    viewport: Viewport,
    text: f32,
    /// Its text black or white with an outline.
    contrast: bool,
    ground: Color,
}

impl Drawn {
    /// A page another keeps as it is drawn — a screen's own memory, which
    /// moves it faster than the canvas could: the canvas then holds only
    /// the places drawn last, for the other to take, and what moves is
    /// moved by it alone, as each [`Change`] says.
    #[must_use]
    pub fn kept_elsewhere() -> Self {
        Self { elsewhere: true, ..Self::default() }
    }

    /// Whether nothing of what was under a thing that moved is kept.
    #[cfg(test)]
    pub(crate) fn is_light(&self) -> bool {
        self.under.is_none()
    }

    /// The pictures that were seen of the page as it was last drawn, by their
    /// handles.
    #[must_use]
    pub fn pictures(&self) -> Vec<u32> {
        self.last.as_ref().map_or_else(Vec::new, |last| last.list.pictures(last.look.viewport.rect))
    }

    /// The page laid out, again if its text is drawn larger or smaller
    /// than when it last was, which its tree does not show.
    fn lay_out(
        &mut self,
        document: &mut Document,
        viewport: Viewport,
        fonts: &mut Fonts,
        images: &Images,
    ) {
        let text = fonts.text_scale();
        if self.text.replace(text).is_some_and(|was| (was - text).abs() > f32::EPSILON) {
            document.fonts_changed();
        }
        lay_out(document, viewport, fonts, images);
    }

    /// The page drawn on `canvas`, over `ground`, which the rest of the
    /// canvas is too: whole, or, when the canvas is as this left it, where
    /// the page changed since. The field in focus is drawn with the
    /// editor's caret and selection, when there is one, at the time given;
    /// its app is told where they are, if they are elsewhere than before.
    pub fn draw(
        &mut self,
        document: &mut Document,
        viewport: Viewport,
        (canvas, fonts, images): (&mut Canvas, &mut Fonts, &Images),
        mut editor: Option<(&mut Editor, Instant)>,
        ground: Color,
    ) -> Change {
        self.lay_out(document, viewport, fonts, images);
        if let Some((editor, now)) = &mut editor {
            editor.follow(document, *now);
            editor.tell(document);
        }
        let list = List::of(document, viewport, images);
        let (text, contrast) = (fonts.text_scale(), fonts.high_contrast());
        let look = Look { viewport, text, contrast, ground };
        let field = editor.as_ref().and_then(|(editor, _)| editor.field());
        let kept = self.last.take().filter(|kept| kept.look == look);
        if kept.is_none() {
            (self.layers, self.under) = (Layers::default(), None);
        }
        let first = kept.as_ref().and_then(|kept| kept.list.first_unlike(&list));
        let kept = kept.filter(|kept| canvas.stamp() == Some(kept.stamp));
        let left = kept.as_ref().and_then(|kept| kept.field);
        let changes = kept.and_then(|kept| Changes::of(&kept.list, &list, viewport));
        // The caret left the one it was in, which is otherwise as it was.
        let carets = [field, left.filter(|left| Some(*left) != field)].into_iter().flatten();
        let carets = carets.flat_map(|field| list.fields(Some(field)).map(|(_, reach)| reach));
        let changes = changes.and_then(|changes| changes.worth(carets, viewport));
        let (change, places) = self.moved(canvas, changes, (viewport, ground));
        let (origin, scale) = ((viewport.rect.x, viewport.rect.y), viewport.factor());
        let layers = &mut self.layers;
        let (under, waiting) = (None, Vec::new());
        let mut painter =
            Painter { canvas, fonts, images, layers, origin, scale, editor, under, waiting };
        let wide = places.iter().map(area).sum::<f32>() > area(&viewport.rect) * WIDE;
        let first = first.filter(|_| wide);
        self.under = painter.places(&list, &places, (self.under.take(), first, ground));
        let canvas = painter.canvas;
        let same = canvas.stamp().filter(|_| places.is_empty());
        let stamp = same.unwrap_or_else(|| canvas.name());
        self.layers.keep(&list.items);
        self.last = Some(Last { stamp, look, list, field });
        change
    }

    /// The canvas with what moved on it moved, or, when nothing is known of
    /// what is on it, bare; what is to be told of that, and the places to be
    /// drawn.
    fn moved(
        &self,
        canvas: &mut Canvas,
        changes: Option<(Option<Moved>, Vec<Rect>)>,
        (viewport, ground): (Viewport, Color),
    ) -> (Change, Vec<Rect>) {
        let Some((moved, places)) = changes else {
            // Kept elsewhere, only what is drawn of it is.
            if !self.elsewhere {
                canvas.clear(ground);
            }
            return (Change::whole(canvas), vec![viewport.rect]);
        };
        if let Some(moved) = moved.filter(|_| !self.elsewhere) {
            canvas.shift(moved.area, moved.by);
        }
        let moved = moved.map(|moved| (canvas.cells(moved.area), moved.by));
        let cells = places.iter().map(|place| canvas.cells(*place)).collect();
        (Change { moved, places: cells }, places)
    }
}

/// What is moved as it is: what is in an area, by whole pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Moved {
    area: Rect,
    by: (i32, i32),
}

/// What is between two drawings of a page.
#[derive(Debug, Default)]
struct Changes {
    moved: Option<Moved>,
    /// Where they are otherwise.
    places: Vec<Rect>,
}

impl Changes {
    /// The changes from `old` to `new`; none when they are not of the same
    /// things in the same order, but for some come or gone together.
    fn of(old: &List, new: &List, viewport: Viewport) -> Option<Self> {
        if old.items.len() != new.items.len() {
            return Self::between(old, new, viewport);
        }
        let mut changes = Self::default();
        // The clips in force, as they were and as they are; and what does
        // not move with the rest, which that must not take along.
        let mut clips = vec![(viewport.rect, viewport.rect)];
        let mut still = Vec::new();
        let reach = old.reach.iter().zip(&new.reach);
        let pairs = old.items.iter().zip(&new.items).zip(reach);
        for (index, ((was, is), (was_to, is_to))) in pairs.enumerate() {
            match (was, is) {
                (Item::Clip(was), Item::Clip(is)) => {
                    clips.push((viewport.place(was), viewport.place(is)));
                }
                (Item::Unclip, Item::Unclip) => _ = clips.pop(),
                (Item::Clip(_) | Item::Unclip, _) | (_, Item::Clip(_) | Item::Unclip) => {
                    return None;
                }
                _ => {
                    let &(old_clip, new_clip) = clips.last()?;
                    let seen = [was_to.intersection(&old_clip), is_to.intersection(&new_clip)];
                    if seen.iter().all(Rect::is_empty) {
                        continue;
                    }
                    let same = old.shows_as(index, new, index);
                    if !(same && changes.follow((was, is), &clips, viewport)) {
                        changes.places.extend(seen.into_iter().filter(|seen| !seen.is_empty()));
                        still.push((was, seen[0]));
                    } else if moved_by(was, is) == Some((0.0, 0.0)) {
                        still.push((is, seen[1]));
                    }
                }
            }
        }
        changes.uncover(&still, viewport);
        Some(changes)
    }

    /// The changes when something is there that was not, or is no longer: all
    /// that is between what is alike before it and after it. None when that
    /// is not whole: a clip begins in it and does not end.
    fn between(old: &List, new: &List, viewport: Viewport) -> Option<Self> {
        let (were, are) = (old.items.len(), new.items.len());
        let most = were.min(are);
        let before = (0..most).take_while(|at| old.is_as(*at, new, *at)).count();
        let ends = (1..=most - before).take_while(|end| old.is_as(were - end, new, are - end));
        let after = ends.count();
        let mut places = old.seen(before..were - after, viewport)?;
        places.extend(new.seen(before..are - after, viewport)?);
        Some(Self { moved: None, places })
    }

    /// What moved, and the places to be drawn again, those of what is
    /// `edited` among them; none when drawing all of the page costs no more.
    fn worth(
        self,
        edited: impl Iterator<Item = Rect>,
        viewport: Viewport,
    ) -> Option<(Option<Moved>, Vec<Rect>)> {
        let places = gathered(self.places.into_iter().chain(edited), viewport.rect);
        let most = area(&viewport.rect) * WORTH;
        (places.iter().map(area).sum::<f32>() < most).then_some((self.moved, places))
    }

    /// Whether `is` is `was` as it was, or moved with the rest that moves.
    fn follow(
        &mut self,
        (was, is): (&Item, &Item),
        clips: &[(Rect, Rect)],
        viewport: Viewport,
    ) -> bool {
        let Some((dx, dy)) = moved_by(was, is) else {
            return false;
        };
        if (dx, dy) == (0.0, 0.0) {
            return clips.last().is_some_and(|(was, is)| was == is);
        }
        let (dx, dy) = (dx * viewport.factor(), dy * viewport.factor());
        let by = (dx.round(), dy.round());
        if (dx - by.0).abs() > WHOLE || (dy - by.1).abs() > WHOLE {
            return false;
        }
        // It scrolled in the innermost clip that did not itself move.
        let area = clips.iter().rev().find(|(was, is)| was == is).map(|(_, area)| *area);
        let moved = area.map(|area| Moved { area, by: (by.0 as i32, by.1 as i32) });
        match (self.moved, moved) {
            (None, Some(_)) => {
                self.moved = moved;
                true
            }
            (Some(_), _) => self.moved == moved,
            (None, None) => false,
        }
    }

    /// What the move leaves bare, and what it takes along that stays.
    fn uncover(&mut self, still: &[(&Item, Rect)], viewport: Viewport) {
        let Some(Moved { area, by: (dx, dy) }) = self.moved else {
            return;
        };
        let (dx, dy) = (dx as f32, dy as f32);
        for (item, seen) in still {
            let covered = seen.intersection(&area);
            if !covered.is_empty() && !is_ground(item, area, viewport) {
                self.places.push(covered);
                self.places.push(covered.translated(dx, dy).intersection(&area));
            }
        }
        if dy < 0.0 {
            self.places.push(Rect::new(area.x, area.bottom() + dy, area.width, -dy));
        } else if dy > 0.0 {
            self.places.push(Rect::new(area.x, area.y, area.width, dy));
        }
        if dx < 0.0 {
            self.places.push(Rect::new(area.right() + dx, area.y, -dx, area.height));
        } else if dx > 0.0 {
            self.places.push(Rect::new(area.x, area.y, dx, area.height));
        }
    }
}

/// Whether `item` is one color all over `area`: moved, it is as it was.
fn is_ground(item: &Item, area: Rect, viewport: Viewport) -> bool {
    let Item::Fill { rect, radius, .. } = item else {
        return false;
    };
    let round = radius.iter().fold(0.0, |most: f32, corner| most.max(*corner));
    let plain = viewport.place(rect).outset(-round * viewport.factor());
    plain.x <= area.x
        && plain.y <= area.y
        && plain.right() >= area.right()
        && plain.bottom() >= area.bottom()
}

#[cfg(test)]
mod tests {
    use bek_dom as dom;

    use super::*;

    const GROUND: Color = Color::rgb(0xF2_F3_F7);
    /// How far a channel may be off: the smoothing of an edge whose place
    /// is rounded another way.
    const LIKE: u8 = 16;
    /// How many pixels may be further off: corners'.
    const FEW: usize = 32;

    /// A list that scrolls between a bar and a round button over it, its
    /// rows cut to their width and each eight of them under a number kept in
    /// sight, and a field.
    fn document() -> Document {
        use std::fmt::Write as _;
        let mut document = Document::new();
        let row = |at| format!("<div class='row'><b>Row {at} of many words</b><i></i></div>");
        let mut rows = String::new();
        for day in 0..5 {
            let of_day: String = (day * 8..day * 8 + 8).map(row).collect();
            let _ = write!(rows, "<section><u>{day}</u>{of_day}</section>");
        }
        let markup = format!(
            "<input id='field' value='typed'><div id='list'>{rows}</div><div id='over'></div>"
        );
        document.set_markup(dom::ROOT, &markup).unwrap().unwrap();
        let sheet = "body { margin: 0; display: flex; flex-direction: column; height: 100vh; } \
            #field { height: 30px; } \
            #list { flex: 1; min-height: 0; overflow-y: auto; background: #ffffff; } \
            u { display: block; width: 30px; height: 18px; margin: 0 auto; \
                border-radius: 9px; position: sticky; top: 3px; background: #1c2733b0; } \
            .row { display: flex; margin: 7px; padding: 5px; border-radius: 9px; \
                   background: #dde6f5; box-shadow: 0 2px 5px #00000040; } \
            .row b { overflow: hidden; width: 90px; white-space: nowrap; } \
            .row i { width: 20px; height: 20px; border-radius: 10px; background: #2f80ed; } \
            #over { position: fixed; right: 10px; bottom: 10px; width: 40px; height: 40px; \
                    border-radius: 20px; background: #f04438; }";
        document.add_stylesheet(sheet).unwrap();
        document
    }

    /// How far a page drawn again and again is from one drawn whole, at
    /// the most, and over how many pixels.
    fn off(again: &Canvas, document: &mut Document, viewport: Viewport) -> (u8, usize) {
        let mut whole = Canvas::new(again.width(), again.height());
        let (mut fonts, images) = (Fonts::new(), Images::default());
        let parts = (&mut whole, &mut fonts, &images);
        Drawn::default().draw(document, viewport, parts, None, GROUND);
        let off = again.rgba().iter().zip(whole.rgba()).map(|(a, b)| a.abs_diff(*b));
        (off.clone().max().unwrap(), off.filter(|off| *off > LIKE).count())
    }

    #[test]
    fn the_caret_is_gone_from_the_field_it_left() {
        let mut document = Document::new();
        let fields = "<input id='one' value='bir'><input id='other' value='ikki'>";
        document.set_markup(crate::dom::ROOT, fields).unwrap().unwrap();
        document.add_stylesheet("input:focus { border-color: #000; box-shadow: none; }").unwrap();
        let [one, other] = ["one", "other"].map(|id| document.element_by_id(id).unwrap());
        let (images, now) = (Images::default(), Instant::now());
        let (mut fonts, mut editor) = (Fonts::new(), Editor::new(now));
        let (mut again, mut whole) = (Canvas::new(300, 200), Canvas::new(300, 200));
        let viewport = Viewport::new(again.bounds(), false);
        let mut drawn = Drawn::default();
        for field in [one, other] {
            document.user_focus(field);
            let parts = (&mut again, &mut fonts, &images);
            drawn.draw(&mut document, viewport, parts, Some((&mut editor, now)), Color::WHITE);
            let parts = (&mut whole, &mut fonts, &images);
            let new = &mut Drawn::default();
            new.draw(&mut document, viewport, parts, Some((&mut editor, now)), Color::WHITE);
        }
        let same = again.rgba() == whole.rgba();
        assert!(same, "as one drawn whole");
    }

    #[test]
    fn a_page_scrolled_and_changed_is_as_one_drawn_whole() {
        for scale in [1.0, 1.5, 3.25] {
            let mut document = document();
            let size = ((200.0 * scale) as u32, (300.0 * scale) as u32);
            let mut canvas = Canvas::new(size.0, size.1);
            let rect = Rect::new(0.0, 0.0, size.0 as f32, size.1 as f32);
            let viewport = Viewport { scale, ..Viewport::new(rect, false) };
            let (mut fonts, images, mut drawn) =
                (Fonts::new(), Images::default(), Drawn::default());
            for (step, dy) in [0.0, 9.0, 0.4, 0.4, 31.0, -17.5, 400.0, -3.0, 9000.0, -60.0]
                .into_iter()
                .enumerate()
            {
                crate::scroll_at(&mut document, viewport, (50.0, 100.0 * scale), (0.0, dy * scale));
                if step == 5 {
                    let over = document.element_by_id("over").unwrap();
                    document.set_attribute(over, "style", "background: #34a853").unwrap();
                }
                let parts = (&mut canvas, &mut fonts, &images);
                drawn.draw(&mut document, viewport, parts, None, GROUND);
                let (most, many) = off(&canvas, &mut document, viewport);
                assert!(many <= FEW, "scale {scale}, step {step}: {many} pixels {most} off");
            }
        }
    }

    /// A picture of one colour.
    fn plain(color: [u8; 4]) -> render::Bitmap {
        render::Bitmap::from_rgba(2, 2, color.repeat(4)).unwrap()
    }

    #[test]
    fn a_picture_put_in_the_place_of_another_is_drawn_alone() {
        let mut images = Images::default();
        let (still, moves) = (images.insert(plain([9; 4])), images.insert(plain([99; 4])));
        let mut document = Document::new();
        let one = |handle| format!("<img src='{handle}'>");
        let markup = format!("{}{}<p>Words</p>", one(still), one(moves));
        document.set_markup(dom::ROOT, &markup).unwrap().unwrap();
        let sheet = "body { margin: 0 } img { display: block; width: 100px }";
        document.add_stylesheet(sheet).unwrap();
        let mut canvas = Canvas::new(200, 300);
        let viewport = Viewport::new(canvas.bounds(), false);
        let (mut fonts, mut drawn) = (Fonts::new(), Drawn::default());
        let mut draw = |document: &mut Document, images: &Images| {
            let parts = (&mut canvas, &mut fonts, images);
            let change = drawn.draw(document, viewport, parts, None, GROUND);
            (change.places, canvas.pixel(50, 50), canvas.pixel(50, 150))
        };
        let (_, first, _) = draw(&mut document, &images);
        assert!(draw(&mut document, &images).0.is_empty(), "nothing is new");
        images.replace(moves, plain([255, 0, 0, 255]));
        let (places, same, red) = draw(&mut document, &images);
        assert_eq!((same, red), (first, Some(Color::rgb(0xFF_00_00))));
        let [place] = places[..] else { panic!("{places:?}") };
        assert!(place.y >= 98 && place.y + place.height <= 202, "{place:?}");
    }

    #[test]
    fn a_page_kept_elsewhere_is_put_together_from_its_changes() {
        let mut document = document();
        let (mut canvas, mut kept) = (Canvas::new(300, 450), Canvas::new(300, 450));
        let viewport = Viewport { scale: 1.5, ..Viewport::new(canvas.bounds(), false) };
        let (mut fonts, images) = (Fonts::new(), Images::default());
        let mut drawn = Drawn::kept_elsewhere();
        for dy in [0.0, 12.0, 30.0, -8.0, 600.0, -20.0] {
            crate::scroll_at(&mut document, viewport, (50.0, 150.0), (0.0, dy));
            let parts = (&mut canvas, &mut fonts, &images);
            let change = drawn.draw(&mut document, viewport, parts, None, GROUND);
            if let Some((area, by)) = change.moved {
                let area = [area.x, area.y, area.width, area.height].map(|side| side as f32);
                kept.shift(Rect::new(area[0], area[1], area[2], area[3]), by);
            }
            for place in change.places {
                kept.take(&canvas, place);
            }
            let (most, many) = off(&kept, &mut document, viewport);
            assert!(many <= FEW, "after {dy}: {many} pixels {most} off");
        }
    }

    #[test]
    fn a_larger_text_lays_the_page_out_again() {
        let mut document = Document::new();
        document.set_markup(dom::ROOT, "<p id='said'>Some words</p>").unwrap().unwrap();
        document.add_stylesheet("body { margin: 0; } p { margin: 0; font-size: 20px; }").unwrap();
        let said = document.element_by_id("said").unwrap();
        let mut canvas = Canvas::new(200, 300);
        let viewport = Viewport::new(canvas.bounds(), false);
        let (mut fonts, images, mut drawn) = (Fonts::new(), Images::default(), Drawn::default());
        let mut tall = |fonts: &mut Fonts| {
            drawn.draw(&mut document, viewport, (&mut canvas, fonts, &images), None, GROUND);
            document.last_layout().and_then(|layout| layout.rect_of(said)).unwrap().h
        };
        let before = tall(&mut fonts);
        fonts.set_text_scale(1.5);
        let after = tall(&mut fonts);
        assert!(after > before * 1.4, "{before} then {after}");
    }

    #[test]
    fn its_text_in_high_contrast_draws_the_page_whole_again() {
        let mut document = document();
        let mut canvas = Canvas::new(200, 300);
        let viewport = Viewport::new(canvas.bounds(), false);
        let (mut fonts, images, mut drawn) = (Fonts::new(), Images::default(), Drawn::default());
        let mut draw = |fonts: &mut Fonts| {
            drawn.draw(&mut document, viewport, (&mut canvas, fonts, &images), None, GROUND)
        };
        draw(&mut fonts);
        assert_eq!(draw(&mut fonts), Change::default());
        fonts.set_high_contrast(true);
        assert_ne!(draw(&mut fonts), Change::default());
        assert_eq!(draw(&mut fonts), Change::default());
    }

    #[test]
    fn nothing_changed_draws_nothing_and_another_hand_on_the_canvas_all() {
        let mut document = document();
        let mut canvas = Canvas::new(200, 300);
        let viewport = Viewport::new(canvas.bounds(), false);
        let (mut fonts, images, mut drawn) = (Fonts::new(), Images::default(), Drawn::default());
        let mut draw = |canvas: &mut Canvas| {
            drawn.draw(&mut document, viewport, (canvas, &mut fonts, &images), None, GROUND);
            canvas.stamp()
        };
        let first = draw(&mut canvas);
        assert_eq!(draw(&mut canvas), first);
        canvas.clear(Color::BLACK);
        assert_ne!(draw(&mut canvas), first);
        assert_ne!(canvas.pixel(2, 100), Some(Color::BLACK), "drawn whole again");
    }
}
