//! How far each thing a page draws reaches on the canvas, and whether one
//! is another moved.

use bek_dom::layout;
use bek_dom::paint::Item;
use render::Rect;

use crate::Viewport;

/// How far a control's marks — a tick, a slider's handle, a list item's
/// number — reach past its box, in the page's pixels.
const MARKS: f32 = 48.0;
/// How far a box's edge may be smoothed past it, in the canvas's pixels.
const EDGE: f32 = 1.0;
/// How unlike two sizes or places may be and be the same, in the page's
/// pixels: as much as their numbers are rounded.
const SAME: f32 = 0.005;

/// Where `item` may draw on the canvas: no less, maybe more.
pub fn bounds(item: &Item, viewport: Viewport) -> Rect {
    let scale = viewport.factor();
    match item {
        Item::Clip(rect)
        | Item::Fill { rect, .. }
        | Item::Gradient { rect, .. }
        | Item::Border { rect, .. }
        | Item::Progress { rect, .. }
        | Item::Field { rect, .. }
        | Item::Shape { rect, .. }
        | Item::Image { rect, .. } => viewport.place(rect).outset(EDGE),
        Item::Shadow { rect, shadow, .. } => viewport
            .place(rect)
            .outset((shadow.blur.max(0.0) + shadow.spread.max(0.0)) * scale + 2.0 * EDGE)
            .translated(shadow.x * scale, shadow.y * scale),
        Item::Text { rect, paragraph } => {
            let tall = paragraph.runs.iter().map(|run| run.font.size).fold(0.0, f32::max) * scale;
            let behind = paragraph.boxes.iter().map(|part| part.over.max(part.under));
            let behind = behind.fold(0.0, f32::max) * scale;
            let place = viewport.place(rect).outset(tall / 2.0 + behind);
            // A line not wrapped goes on past its box.
            if paragraph.wrap { place } else { Rect { width: viewport.rect.width + tall, ..place } }
        }
        Item::Unclip => viewport.rect,
        other => {
            rect_of(other).map_or(viewport.rect, |rect| viewport.place(rect).outset(MARKS * scale))
        }
    }
}

fn rect_of(item: &Item) -> Option<&layout::Rect> {
    match item {
        Item::Unclip => None,
        Item::Clip(rect)
        | Item::Shadow { rect, .. }
        | Item::Fill { rect, .. }
        | Item::Gradient { rect, .. }
        | Item::Border { rect, .. }
        | Item::Text { rect, .. }
        | Item::Image { rect, .. }
        | Item::Field { rect, .. }
        | Item::Select { rect, .. }
        | Item::Check { rect, .. }
        | Item::Range { rect, .. }
        | Item::Progress { rect, .. }
        | Item::Shape { rect, .. }
        | Item::Marker { rect, .. } => Some(rect),
    }
}

/// How far `is` is from `was`, when it is the same but for its place;
/// exactly nothing when it has not moved.
pub fn moved_by(was: &Item, is: &Item) -> Option<(f32, f32)> {
    let (from, to) = (rect_of(was)?, rect_of(is)?);
    if (from.w - to.w).abs() > SAME || (from.h - to.h).abs() > SAME || !alike(was, is) {
        return None;
    }
    let by = (to.x - from.x, to.y - from.y);
    Some(if by.0.abs() <= SAME && by.1.abs() <= SAME { (0.0, 0.0) } else { by })
}

/// Whether they are the same wherever they are. What a page has most of is
/// compared as it is; the rest, a copy of one put where the other was.
fn alike(was: &Item, is: &Item) -> bool {
    if let (Item::Text { paragraph: was, .. }, Item::Text { paragraph: is, .. }) = (was, is) {
        return was == is;
    }
    let mut there = is.clone();
    if let (Some(to), Some(from)) = (rect_in(&mut there), rect_of(was)) {
        *to = *from;
    }
    *was == there
}

fn rect_in(item: &mut Item) -> Option<&mut layout::Rect> {
    match item {
        Item::Unclip => None,
        Item::Clip(rect)
        | Item::Shadow { rect, .. }
        | Item::Fill { rect, .. }
        | Item::Gradient { rect, .. }
        | Item::Border { rect, .. }
        | Item::Text { rect, .. }
        | Item::Image { rect, .. }
        | Item::Field { rect, .. }
        | Item::Select { rect, .. }
        | Item::Check { rect, .. }
        | Item::Range { rect, .. }
        | Item::Progress { rect, .. }
        | Item::Shape { rect, .. }
        | Item::Marker { rect, .. } => Some(rect),
    }
}
