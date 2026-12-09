//! A finger, or the mouse, on a slider (an `input` of type range): its
//! value set to where it is along the slider's track, within its `min` and
//! `max` and by its `step`, as a phone's slider follows a finger. While it
//! moves the page is told (`input`); once it is let go, too (`change`).

use bek_dom::{Document, NodeId};

/// The value the slider `id` takes at `x`, in the page's pixels, along
/// its track as the last layout drew it; `None` when it is no slider.
pub(crate) fn value_at(document: &Document, id: NodeId, x: f32) -> Option<String> {
    let element = document.node(id)?.element()?;
    if element.tag != "input" || element.input_type() != "range" {
        return None;
    }
    let number = |name: &str, or: f32| {
        element.attr(name).and_then(|text| text.trim().parse::<f32>().ok()).unwrap_or(or)
    };
    let (min, max) = (number("min", 0.0), number("max", 100.0));
    let step = number("step", 1.0).max(f32::EPSILON);
    let track = document.last_layout()?.rect_of(id)?;
    let along = if track.w > 0.0 { ((x - track.x) / track.w).clamp(0.0, 1.0) } else { 0.0 };
    let value = min + ((along * (max - min)) / step).round() * step;
    Some(value.clamp(min.min(max), max.max(min)).to_string())
}

/// The slider `id` set to its value at `x`; `done` when the finger is
/// lifted. Whether it is a slider.
pub(crate) fn slide(document: &mut Document, id: NodeId, x: f32, done: bool) -> bool {
    let Some(value) = value_at(document, id, x) else {
        return false;
    };
    let _ = document.slide(id, &value, done);
    true
}
