//! What a page draws larger, turned, or moving (`transform`, a transition, an
//! animation): drawn once as it is laid out, on a canvas of its own, and laid
//! over the page as it is now, as often as that changes. So a menu that grows
//! and a sheet that rises are drawn at a screen's own rate, however much is
//! in them.

use bek_dom::paint::Item;
use bek_dom::transform::Matrix;
use bek_dom::{NodeId, layout};
use render::{Canvas, Laid, Rect};

use crate::Viewport;
use crate::bounds::bounds;
use crate::painter::Painter;

/// How many times larger it is drawn than it is laid out, so that its edges
/// are sharp when it is laid over the page larger: the first of these that is
/// enough.
const SIZES: [f32; 5] = [1.0, 1.5, 2.0, 3.0, 4.0];
/// How much larger than it was drawn it may be laid, still sharp.
const SHARP: f32 = 1.15;
/// The most of it kept, in canvases of the page's: what is larger is drawn
/// only where it is seen.
const MOST: f32 = 3.0;

/// The layers of a page as they were drawn last.
#[derive(Default)]
pub struct Layers {
    kept: Vec<Kept>,
}

struct Kept {
    node: NodeId,
    items: Vec<Item>,
    /// Which of the pictures it shows by its handles it was drawn with.
    turn: u64,
    sheet: Sheet,
    canvas: Canvas,
}

/// A layer drawn, to be laid over the page: where, how much of it, and
/// within what; and whether it is kept for the next time.
pub struct Waiting {
    kept: Kept,
    matrix: [f32; 6],
    opacity: f32,
    within: Rect,
    again: bool,
}

impl Waiting {
    fn laid(&self) -> Laid<'_> {
        let Self { matrix, opacity, within, .. } = *self;
        Laid { picture: &self.kept.canvas, matrix, opacity, within }
    }
}

/// How a layer is drawn on its own canvas.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Sheet {
    /// How many of its pixels a pixel of the page's is.
    scale: f32,
    /// Where on the page's canvas, as far as it is past whole pixels, the
    /// top left of its box is: it is smoothed as it would be there.
    past: (f32, f32),
    /// Where its canvas is, from the whole pixels of that corner.
    area: Rect,
}

/// A layer of the display list.
#[derive(Clone, Copy)]
pub struct Layer<'a> {
    node: NodeId,
    rect: &'a layout::Rect,
    matrix: &'a Matrix,
    opacity: f32,
    items: &'a [Item],
}

impl<'a> Layer<'a> {
    pub fn of(item: &'a Item) -> Option<Self> {
        let Item::Layer { node, rect, matrix, opacity, items } = item else {
            return None;
        };
        Some(Self { node: *node, rect, matrix, opacity: *opacity, items })
    }

    /// Whether it is the same but for its place.
    pub fn is_as(&self, other: &Self) -> bool {
        let same = (other.opacity - self.opacity).abs() < f32::EPSILON;
        same && self.matrix == other.matrix && self.items == other.items
    }

    /// What takes a place in it, in the page's pixels from its corner, to the
    /// canvas, the corner itself being at `corner` there.
    fn onto(&self, corner: (f32, f32), scale: f32) -> Matrix {
        let larger = Matrix([scale, 0.0, 0.0, scale, corner.0, corner.1]);
        larger.after(self.matrix)
    }

    /// How far it reaches on the canvas.
    pub fn reach(&self, viewport: Viewport) -> Rect {
        let corner = viewport.place(self.rect);
        let onto = self.onto((corner.x, corner.y), viewport.factor());
        // Its places as they are, in the page's pixels.
        let whole = Rect::new(0.0, 0.0, viewport.rect.width, viewport.rect.height);
        let drawn = extent(self.items, Viewport { rect: whole, ..viewport });
        let back = 1.0 / viewport.factor();
        let there =
            Rect::new(drawn.x * back, drawn.y * back, drawn.width * back, drawn.height * back);
        around(&onto, there).outset(1.0)
    }
}

/// How far `items` reach, what clips them counted.
fn extent(items: &[Item], viewport: Viewport) -> Rect {
    let mut clips: Vec<Rect> = Vec::new();
    let mut all: Option<Rect> = None;
    for item in items {
        let within = |reach: Rect| clips.last().map_or(reach, |clip| clip.intersection(&reach));
        match item {
            Item::Unclip => _ = clips.pop(),
            Item::Clip(rect) => clips.push(within(viewport.place(rect))),
            _ => {
                let reach = within(bounds(item, viewport));
                if !reach.is_empty() {
                    all = Some(all.map_or(reach, |all| joined(all, reach)));
                }
            }
        }
    }
    all.unwrap_or_default()
}

fn joined(one: Rect, other: Rect) -> Rect {
    let (x, y) = (one.x.min(other.x), one.y.min(other.y));
    let (right, bottom) = (one.right().max(other.right()), one.bottom().max(other.bottom()));
    Rect::new(x, y, right - x, bottom - y)
}

fn around(matrix: &Matrix, rect: Rect) -> Rect {
    let rect = layout::Rect { x: rect.x, y: rect.y, w: rect.width, h: rect.height };
    let there = matrix.around(&rect);
    Rect::new(there.x, there.y, there.w, there.h)
}

/// Whether `node` is a field among `items`, or in a layer of them.
pub fn has_field(items: &[Item], node: NodeId) -> bool {
    items.iter().any(|item| match item {
        Item::Field { node: field, .. } => *field == node,
        Item::Layer { items, .. } => has_field(items, node),
        _ => false,
    })
}

/// The first of `items`, or of what is in a layer of them, that `wanted`
/// takes; and how far from its own place it is drawn, as its middle is.
pub fn find<T>(
    items: Vec<Item>,
    wanted: &mut impl FnMut(Item) -> Option<(T, layout::Rect)>,
) -> Option<(T, layout::Rect)> {
    items.into_iter().find_map(|item| match item {
        Item::Layer { rect: corner, matrix, items, .. } => {
            let (found, mut rect) = find(items, wanted)?;
            let middle = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
            let there = matrix.apply(middle.0, middle.1);
            rect.x += corner.x + there.0 - middle.0;
            rect.y += corner.y + there.1 - middle.1;
            Some((found, rect))
        }
        item => wanted(item),
    })
}

impl Layers {
    /// Only those that are still among `items`.
    pub fn keep(&mut self, items: &[Item]) {
        if self.kept.is_empty() {
            return;
        }
        let mut there = Vec::new();
        nodes(items, &mut there);
        self.kept.retain(|kept| there.contains(&kept.node));
    }

    /// The layer as it was drawn, if it was so, taken out.
    fn take(&mut self, layer: &Layer<'_>, sheet: Sheet, turn: u64) -> Option<Kept> {
        let at = self.kept.iter().position(|kept| kept.node == layer.node)?;
        let kept = self.kept.swap_remove(at);
        let same = kept.sheet == sheet && kept.turn == turn && kept.items == layer.items;
        same.then_some(kept)
    }
}

fn nodes(items: &[Item], out: &mut Vec<NodeId>) {
    for item in items {
        if let Item::Layer { node, items, .. } = item {
            out.push(*node);
            nodes(items, out);
        }
    }
}

impl Painter<'_> {
    /// A layer laid over the page, drawn first if it is not kept as it is.
    pub fn layer(&mut self, layer: &Layer<'_>) {
        let corner = self.place(layer.rect);
        let onto = layer.onto((corner.x, corner.y), self.scale);
        let onto = match layer.matrix.only_moves() {
            // To whole pixels, as what scrolls: letters are as sharp.
            Some(_) => settled(onto, (corner.x, corner.y)),
            None => onto,
        };
        let Some(sheet) = self.sheet(layer, &onto, (corner.x, corner.y)) else {
            return;
        };
        let turn = self.images.turn_of_all(layer.items);
        let kept = self.layers.take(layer, sheet, turn);
        let kept = kept.unwrap_or_else(|| self.draw_layer(layer, sheet, turn));
        let back = 1.0 / sheet.scale;
        let from = (sheet.area.x - sheet.past.0, sheet.area.y - sheet.past.1);
        let own = Matrix([back, 0.0, 0.0, back, from.0 * back, from.1 * back]);
        // Where a caret blinks is drawn anew each time.
        let edited = self.editor.as_ref().and_then(|(editor, _)| editor.field());
        let again = !edited.is_some_and(|field| has_field(layer.items, field));
        let (matrix, opacity) = (onto.after(&own).0, layer.opacity);
        self.waiting.push(Waiting {
            kept,
            matrix,
            opacity,
            within: self.canvas.clip_rect(),
            again,
        });
    }

    /// What waits to be laid on the canvas, laid.
    pub fn lay_waiting(&mut self) {
        let (under, waiting) = (self.under.take(), std::mem::take(&mut self.waiting));
        if under.is_none() && waiting.is_empty() {
            return;
        }
        let laid: Vec<Laid<'_>> = waiting.iter().map(Waiting::laid).collect();
        self.canvas.lay_all(under, &laid);
        let again = waiting.into_iter().filter(|waiting| waiting.again);
        self.layers.kept.extend(again.map(|waiting| waiting.kept));
    }

    /// How a layer that `onto` takes to the canvas is to be drawn; none when
    /// nothing of it is to be seen.
    fn sheet(&self, layer: &Layer<'_>, onto: &Matrix, corner: (f32, f32)) -> Option<Sheet> {
        let [xx, yx, xy, yy, ..] = layer.matrix.0;
        let larger = xx.hypot(yx).max(xy.hypot(yy));
        let size = SIZES.into_iter().find(|size| larger <= size * SHARP).unwrap_or(SIZES[4]);
        let scale = self.scale * size;
        let past = match layer.matrix.only_moves() {
            Some(_) => (corner.0 - corner.0.floor(), corner.1 - corner.1.floor()),
            None => (0.0, 0.0),
        };
        let page = self.canvas.bounds();
        let there = Rect::new(past.0, past.1, page.width * size, page.height * size);
        let area = extent(layer.items, Viewport { scale, ..Viewport::new(there, false) });
        let most = page.width * page.height * MOST;
        let area = if area.width * area.height > most {
            let seen = around(&onto.inverse()?, self.canvas.clip_rect());
            let seen = Rect::new(
                past.0 + seen.x * scale,
                past.1 + seen.y * scale,
                seen.width * scale,
                seen.height * scale,
            );
            area.intersection(&seen.outset(2.0))
        } else {
            area
        };
        let (left, top) = (area.x.floor(), area.y.floor());
        let area = Rect::new(left, top, area.right().ceil() - left, area.bottom().ceil() - top);
        let small = area.width * area.height <= most * size * size;
        (!area.is_empty() && small).then_some(Sheet { scale, past, area })
    }

    fn draw_layer(&mut self, layer: &Layer<'_>, sheet: Sheet, turn: u64) -> Kept {
        let mut canvas = Canvas::new(sheet.area.width as u32, sheet.area.height as u32);
        let origin = (sheet.past.0 - sheet.area.x, sheet.past.1 - sheet.area.y);
        let size = Rect::new(origin.0, origin.1, canvas.width() as f32, canvas.height() as f32);
        let viewport = Viewport { scale: sheet.scale, ..Viewport::new(size, false) };
        let reach: Vec<Rect> = layer.items.iter().map(|item| bounds(item, viewport)).collect();
        let mut painter = Painter {
            canvas: &mut canvas,
            fonts: self.fonts,
            images: self.images,
            layers: self.layers,
            origin,
            scale: sheet.scale,
            editor: self.editor.as_mut().map(|(editor, now)| (&mut **editor, *now)),
            under: None,
            waiting: Vec::new(),
        };
        painter.items(layer.items.iter().zip(&reach));
        Kept { node: layer.node, items: layer.items.to_vec(), turn, sheet, canvas }
    }
}

/// `onto` with what it moves by to whole pixels from `corner`.
fn settled(onto: Matrix, corner: (f32, f32)) -> Matrix {
    let [xx, yx, xy, yy, dx, dy] = onto.0;
    let whole = |at: f32, from: f32| from + (at - from).round();
    Matrix([xx, yx, xy, yy, whole(dx, corner.0), whole(dy, corner.1)])
}

#[cfg(test)]
mod tests {
    use bek_dom::{Document, ROOT};
    use render::{Color, Fonts};

    use super::*;
    use crate::{Drawn, Editor, Images, element_at, on_screen, scroll_at};

    const GROUND: Color = Color::rgb(0xF2_F3_F7);
    const SIZE: (u32, u32) = (300, 420);

    /// A page as it is drawn again and again, and beside it drawn whole.
    struct Shown {
        document: Document,
        drawn: Drawn,
        canvas: Canvas,
        /// The same kept elsewhere, as a screen's own memory keeps it: what
        /// draws it, and on what, and what is kept.
        apart: (Drawn, Canvas, Canvas),
        fonts: Fonts,
        viewport: Viewport,
        editor: Editor,
    }

    impl Shown {
        /// A list of rows, a field under it, and over them a menu, a shade
        /// and a sheet.
        fn new() -> Self {
            use std::fmt::Write as _;
            let mut rows = String::new();
            for at in 0..30 {
                let _ = write!(rows, "<p id='r{at}'>Row {at} of a few words</p>");
            }
            let markup = format!(
                "<div id='list'>{rows}</div><input id='field' value='typed'>\
                 <div id='shade'></div><div id='menu'><b>Reply</b><b>Copy</b></div>\
                 <div id='sheet'><h3>Share with</h3><button id='go'>Go</button></div>"
            );
            let sheet = "body { margin: 0; display: flex; flex-direction: column; height: 100vh } \
                #list { flex: 1; min-height: 0; overflow-y: auto; background: #fff } \
                p { margin: 6px; padding: 6px; border-radius: 8px; background: #dde6f5; \
                    box-shadow: 0 2px 5px #0004 } #field { height: 30px } \
                #shade { position: fixed; left: 0; top: 0; width: 100%; height: 100%; \
                         background: #000; opacity: 0; transform: scale(1.0001) } \
                #menu { position: fixed; left: 40px; top: 60px; width: 90px; background: #fff; \
                        border-radius: 10px; box-shadow: 0 4px 12px #0006; \
                        transform-origin: 0 0; transform: scale(0) } b { display: block } \
                #sheet { position: fixed; left: 0; bottom: 0; width: 100%; height: 120px; \
                         background: #eee; transform: rotate(0.01deg) translateY(130px) }";
            let mut document = Document::new();
            document.set_markup(ROOT, &markup).unwrap().unwrap();
            document.add_stylesheet(sheet).unwrap();
            let field = document.element_by_id("field").unwrap();
            document.user_focus(field);
            let canvas = Canvas::new(SIZE.0, SIZE.1);
            let viewport = Viewport { scale: 1.5, ..Viewport::new(canvas.bounds(), false) };
            let (drawn, fonts) = (Drawn::default(), Fonts::new());
            let editor = Editor::new(std::time::Instant::now());
            let apart = Canvas::new(SIZE.0, SIZE.1);
            let apart = (Drawn::kept_elsewhere(), apart, Canvas::new(SIZE.0, SIZE.1));
            Self { document, drawn, canvas, apart, fonts, viewport, editor }
        }

        fn id(&self, name: &str) -> NodeId {
            self.document.element_by_id(name).unwrap()
        }

        fn style(&mut self, name: &str, style: &str) {
            let node = self.id(name);
            self.document.set_attribute(node, "style", style).unwrap();
        }

        /// Drawn again; how many pixels are otherwise than drawn whole, or
        /// kept elsewhere otherwise.
        fn draw(&mut self) -> usize {
            let now = std::time::Instant::now();
            let images = &Images::default();
            let parts = (&mut self.canvas, &mut self.fonts, images);
            let editor = Some((&mut self.editor, now));
            self.drawn.draw(&mut self.document, self.viewport, parts, editor, GROUND);
            let mut whole = Canvas::new(SIZE.0, SIZE.1);
            let parts = (&mut whole, &mut self.fonts, images);
            let editor = Some((&mut self.editor, now));
            Drawn::default().draw(&mut self.document, self.viewport, parts, editor, GROUND);
            let (drawn, canvas, kept) = &mut self.apart;
            let parts = (&mut *canvas, &mut self.fonts, images);
            let editor = Some((&mut self.editor, now));
            let change = drawn.draw(&mut self.document, self.viewport, parts, editor, GROUND);
            if let Some((area, by)) = change.moved {
                let area = [area.x, area.y, area.width, area.height].map(|side| side as f32);
                kept.shift(Rect::new(area[0], area[1], area[2], area[3]), by);
            }
            for place in change.places {
                kept.take(canvas, place);
            }
            let off = |canvas: &Canvas| {
                let pairs = canvas.rgba().iter().zip(whole.rgba());
                pairs.filter(|(a, b)| a.abs_diff(**b) > 16).count()
            };
            off(&self.canvas).max(off(kept))
        }
    }

    #[test]
    fn a_page_drawn_again_as_things_move_over_it_is_as_one_drawn_whole() {
        let mut shown = Shown::new();
        assert_eq!(shown.draw(), 0);
        for step in 1..=10_i16 {
            let part = f32::from(step) / 10.0;
            shown.style("shade", &format!("opacity: {}", part * 0.5));
            shown.style("menu", &format!("transform: scale({part}); opacity: {part}"));
            shown.style(
                "sheet",
                &format!("transform: rotate(0.01deg) translateY({}px)", 130 - step * 13),
            );
            if step == 7 {
                scroll_at(&mut shown.document, shown.viewport, (50.0, 100.0), (0.0, 30.0));
            }
            let off = shown.draw();
            assert!(off < 8, "step {step}: {off}");
            assert!(step < 3 || !shown.drawn.is_light(), "the list is drawn once");
        }
        // Over, and the page as it was under them.
        shown.style("shade", "opacity: 0");
        shown.style("menu", "transform: none");
        assert!(shown.draw() < 8);
        assert!(shown.drawn.is_light(), "nothing is kept that nothing moves over");
    }

    #[test]
    fn what_is_drawn_larger_is_found_there_and_its_letters_are_sharp() {
        let mut shown = Shown::new();
        shown.style("sheet", "transform: scale(2); transform-origin: 0 100%");
        shown.draw();
        let go = shown.id("go");
        let place = on_screen(&shown.document, go, shown.viewport).unwrap();
        let (x, y) = (place.center_x(), place.center_y());
        let found = element_at(&mut shown.document, shown.viewport, &mut shown.fonts, (x, y));
        assert_eq!(found, Some(go));
        // The same letters at twice the size, not a small picture of them.
        let mut other = Shown::new();
        other.style("sheet", "transform: none; zoom: 1");
        other.viewport.scale *= 2.0;
        other.draw();
        let dark = |canvas: &Canvas, place: Rect| {
            let part = canvas.cropped(place).unwrap();
            part.rgba().chunks(4).filter(|pixel| pixel[1] < 90).count()
        };
        let other_place = on_screen(&other.document, other.id("go"), other.viewport).unwrap();
        let (one, two) = (dark(&shown.canvas, place), dark(&other.canvas, other_place));
        assert!(one * 10 > two * 8 && one > 40, "{one} dark pixels, {two} drawn so");
    }

    #[test]
    fn a_field_in_a_layer_is_edited_where_it_is_drawn() {
        let mut shown = Shown::new();
        let markup = "<div id='box'><input id='in' value='some words'></div>";
        shown.document.set_markup(ROOT, markup).unwrap().unwrap();
        let sheet = "#box { padding: 20px; transform: scale(1.2) } #in { width: 100px }";
        shown.document.add_stylesheet(sheet).unwrap();
        let field = shown.id("in");
        shown.document.user_focus(field);
        assert_eq!(shown.draw(), 0);
        let place = on_screen(&shown.document, field, shown.viewport).unwrap();
        let at = (place.x + place.width * 0.4, place.center_y());
        let now = std::time::Instant::now();
        let Shown { document, fonts, editor, viewport, .. } = &mut shown;
        assert!(editor.tap((document, *viewport, fonts), at, 1, now));
        assert!((2..9).contains(&editor.caret()), "{}", editor.caret());
    }
}
