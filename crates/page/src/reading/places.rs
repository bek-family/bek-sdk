//! Where the things of a page are: on the screen, as far as they show; which
//! is under a finger; where a tap finds one; brought where they show; and a
//! slider moved a step.

use bek_dom::{Document, Node, NodeId};
use render::{Fonts, Rect};

use super::Thing;
use crate::{Viewport, element_at, on_screen};

/// Of how much a slider's way is a step, if its own is smaller.
const STEPS: f32 = 20.0;
/// Into how many parts each way a box is looked through for its thing.
const FINE: u8 = 24;
/// How far from the edge of what scrolls a thing is brought, in the page's
/// pixels: clear of a bar at the page's foot, and with the next one there.
const EDGE: f32 = 80.0;

/// The part of `thing`'s box that shows on the screen: within the page and
/// all that scrolls it; none where nothing of it does.
#[must_use]
pub fn visible(document: &Document, viewport: Viewport, thing: &Thing) -> Option<Rect> {
    let mut shown = on_screen(document, thing.place, viewport)?.intersection(&viewport.rect);
    for container in scrolling(document, thing.place) {
        shown = shown.intersection(&on_screen(document, container, viewport)?);
    }
    Some(shown).filter(|shown| !shown.is_empty())
}

/// What scrolls `id`, the nearest first, but for the page itself.
fn scrolling(document: &Document, id: NodeId) -> Vec<NodeId> {
    let mut around = document.parent(id);
    let mut found = Vec::new();
    while let Some(each) = around.filter(|each| *each != crate::dom::ROOT) {
        if document.max_scroll(each) != (0.0, 0.0) {
            found.push(each);
        }
        around = document.parent(each);
    }
    found
}

/// Which of `things` is at `at` on the screen: the innermost that has what
/// is there, else the smallest whose box is there and that nothing covers.
#[must_use]
pub fn thing_at(
    document: &mut Document,
    viewport: Viewport,
    fonts: &mut Fonts,
    things: &[Thing],
    at: (f32, f32),
) -> Option<usize> {
    let under = element_at(document, viewport, fonts, at)?;
    let mut each = Some(under);
    while let Some(id) = each {
        if let Some(found) = things.iter().position(|thing| thing.node == id || thing.place == id) {
            return Some(found);
        }
        each = document.parent(id);
    }
    let area = |rect: &Rect| rect.width * rect.height;
    let there = things.iter().enumerate().filter(|(_, thing)| is_within(document, thing, under));
    let there = there.filter_map(|(index, thing)| {
        Some((index, visible(document, viewport, thing).filter(|rect| rect.contains(at.0, at.1))?))
    });
    there.min_by(|(_, one), (_, other)| area(one).total_cmp(&area(other))).map(|(index, _)| index)
}

/// Whether `thing` is in `around`.
fn is_within(document: &Document, thing: &Thing, around: NodeId) -> bool {
    let mut each = Some(thing.place);
    while let Some(id) = each {
        if id == around {
            return true;
        }
        each = document.parent(id);
    }
    false
}

/// Where a tap finds the thing at `index`, and not one in it nor what lies
/// over it; none where nothing of it shows.
#[must_use]
pub fn spot(
    document: &mut Document,
    viewport: Viewport,
    fonts: &mut Fonts,
    things: &[Thing],
    index: usize,
) -> Option<(f32, f32)> {
    let shown = visible(document, viewport, things.get(index)?)?;
    // A link in a text may be anywhere in it.
    let fine = (1..FINE).map(|step| f32::from(step) / f32::from(FINE)).collect::<Vec<_>>();
    [&[0.5, 0.25, 0.75, 0.1, 0.9], fine.as_slice()].into_iter().find_map(|along| {
        let places = along.iter().flat_map(|down| along.iter().map(move |across| (across, down)));
        let mut places = places
            .map(|(across, down)| (shown.x + shown.width * across, shown.y + shown.height * down));
        places.find(|at| thing_at(document, viewport, fonts, things, *at) == Some(index))
    })
}

/// What scrolls `thing` scrolled just as far as it takes to show it, a
/// little of what is beyond it too. Whether anything moved.
pub fn bring(document: &mut Document, viewport: Viewport, thing: &Thing) -> bool {
    let (width, height) = (viewport.env().width, viewport.env().height);
    // The page itself, in its own pixels.
    let whole = Viewport::new(Rect::new(0.0, 0.0, width, height), false);
    let mut moved = false;
    for container in scrolling(document, thing.place).into_iter().chain([crate::dom::ROOT]) {
        moved |= bring_in(document, whole, container, thing.place);
    }
    moved
}

fn bring_in(document: &mut Document, whole: Viewport, container: NodeId, id: NodeId) -> bool {
    let Some(target) = on_screen(document, id, whole) else {
        return false;
    };
    let area = on_screen(document, container, whole).filter(|_| container != crate::dom::ROOT);
    let seen = area.unwrap_or(whole.rect);
    let most = document.max_scroll(container);
    let (x, y) = document.scroll.get(&container).copied().unwrap_or((0.0, 0.0));
    let (x, y) = (x.clamp(0.0, most.0), y.clamp(0.0, most.1));
    let next = (
        (x + past((target.x, target.width), (seen.x, seen.width))).clamp(0.0, most.0),
        (y + past((target.y, target.height), (seen.y, seen.height))).clamp(0.0, most.1),
    );
    if next == (x, y) {
        return false;
    }
    document.scroll.insert(container, next);
    true
}

/// How far what is `from` along and `long` is past the edges of what shows
/// from `start` on, `room` long: less than nothing before its start.
fn past((from, long): (f32, f32), (start, room): (f32, f32)) -> f32 {
    let edge = EDGE.min((room - long).max(0.0) / 2.0);
    let before = from - start - edge;
    if before < 0.0 { before } else { (from + long - (start + room - edge)).clamp(0.0, before) }
}

/// The slider `id` moved a step up, or down, and the page told, as when a
/// finger lets it go. Whether it is a slider that moved.
pub fn nudge(document: &mut Document, id: NodeId, up: bool) -> bool {
    let Some(element) = document.node(id).and_then(Node::element) else {
        return false;
    };
    if element.tag != "input" || element.input_type() != "range" {
        return false;
    }
    let number = |name: &str, or: f32| {
        element.attr(name).and_then(|text| text.trim().parse::<f32>().ok()).unwrap_or(or)
    };
    let (least, most) = (number("min", 0.0), number("max", 100.0));
    let own = number("step", 1.0).max(f32::EPSILON);
    let step = own * ((most - least) / STEPS / own).ceil().max(1.0);
    let was = element.value.trim().parse::<f32>().unwrap_or(least);
    let is = (if up { was + step } else { was - step }).clamp(least.min(most), most.max(least));
    if (is - was).abs() < f32::EPSILON {
        return false;
    }
    document.slide(id, &is.to_string(), true).is_ok()
}
