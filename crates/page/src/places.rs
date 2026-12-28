//! The places of a page to be drawn again, put together as few boxes that
//! do not meet. What lies over a list that scrolls — a bar with its shadow,
//! a round button — is drawn again where it is and where the list took it:
//! as one box around all of that, most of the page would be.

use render::Rect;

/// The most places drawn apart.
const MOST: usize = 6;
/// How much more is drawn, in pixels, rather than one place more: what is
/// on the edge between two is drawn in both.
const CHEAP: f32 = 20_000.0;
/// The most places, and boxes they are cut into, looked at so closely: more
/// are joined as they meet.
const FEW: usize = 24;

/// `places`, each made of whole pixels within `page`, as boxes that do not
/// meet, no more than a few.
pub fn gathered(places: impl Iterator<Item = Rect>, page: Rect) -> Vec<Rect> {
    let mut apart: Vec<Rect> = Vec::new();
    for place in places {
        let place = whole(place).intersection(&page);
        if place.is_empty() || apart.iter().any(|other| holds(other, &place)) {
            continue;
        }
        apart.retain(|other| !holds(&place, other));
        apart.push(place);
    }
    let cut = if apart.len() > FEW { Vec::new() } else { cut(&apart) };
    if cut.is_empty() || cut.len() > FEW { met(apart) } else { joined(cut) }
}

/// The least box of whole pixels around `place`, and a pixel more on each
/// side.
fn whole(place: Rect) -> Rect {
    let (left, top) = (place.x.floor() - 1.0, place.y.floor() - 1.0);
    let (right, bottom) = (place.right().ceil() + 1.0, place.bottom().ceil() + 1.0);
    Rect::new(left, top, right - left, bottom - top)
}

/// Whether all of `other` is in `place`.
fn holds(place: &Rect, other: &Rect) -> bool {
    place.x <= other.x
        && place.y <= other.y
        && place.right() >= other.right()
        && place.bottom() >= other.bottom()
}

/// All that `places` cover, cut into boxes that do not meet: from each
/// height where one begins or ends to the next, what is covered across, and
/// those alike one under another as one.
fn cut(places: &[Rect]) -> Vec<Rect> {
    let mut heights: Vec<f32> = places.iter().flat_map(|place| [place.y, place.bottom()]).collect();
    heights.sort_by(f32::total_cmp);
    heights.dedup();
    let mut boxes: Vec<Rect> = Vec::new();
    for rows in heights.windows(2) {
        let (top, bottom) = (rows[0], rows[1]);
        let here = places.iter().filter(|place| place.y <= top && place.bottom() >= bottom);
        for (left, right) in across(here) {
            let above = boxes
                .iter_mut()
                .find(|above| (above.x, above.right(), above.bottom()) == (left, right, top));
            match above {
                Some(above) => above.height = bottom - above.y,
                None => boxes.push(Rect::new(left, top, right - left, bottom - top)),
            }
        }
    }
    boxes
}

/// Where along a row `places` are, those that meet as one.
fn across<'a>(places: impl Iterator<Item = &'a Rect>) -> Vec<(f32, f32)> {
    let mut sides: Vec<(f32, f32)> = places.map(|place| (place.x, place.right())).collect();
    sides.sort_by(|one, other| one.0.total_cmp(&other.0));
    let mut apart: Vec<(f32, f32)> = Vec::new();
    for (left, right) in sides {
        match apart.last_mut() {
            Some(last) if left <= last.1 => last.1 = last.1.max(right),
            _ => apart.push((left, right)),
        }
    }
    apart
}

/// `boxes` with those joined that cost less so than apart, and as many more
/// as there are too many, those first that the box around both is the least
/// larger than.
fn joined(mut boxes: Vec<Rect>) -> Vec<Rect> {
    while let Some((place, more)) = nearest(&boxes) {
        if boxes.len() <= MOST && more > CHEAP {
            break;
        }
        boxes.retain(|each| !meet(each, &place));
        boxes.push(place);
    }
    boxes
}

/// The box around two of `boxes`, and around every other that it meets, that
/// is the least larger than they are; and how much larger it is.
fn nearest(boxes: &[Rect]) -> Option<(Rect, f32)> {
    let pairs = (0..boxes.len()).flat_map(|other| (0..other).map(move |one| (one, other)));
    let joined = pairs.map(|(one, other)| {
        let place = around_all(around(boxes[one], boxes[other]), boxes);
        let there = boxes.iter().filter(|each| meet(each, &place)).map(area);
        (place, area(&place) - there.sum::<f32>())
    });
    joined.min_by(|one, other| one.1.total_cmp(&other.1))
}

/// The box around `place` and every one of `boxes` that meets it, or meets
/// what that then is.
fn around_all(mut place: Rect, boxes: &[Rect]) -> Rect {
    loop {
        let meeting = boxes.iter().filter(|each| meet(each, &place));
        let all = meeting.fold(place, |all, each| around(all, *each));
        if all == place {
            return place;
        }
        place = all;
    }
}

/// `places` with those that meet made one: no more than a few.
fn met(places: Vec<Rect>) -> Vec<Rect> {
    let mut apart: Vec<Rect> = Vec::new();
    for mut place in places {
        while let Some(at) = apart.iter().position(|other| meet(other, &place)) {
            place = around(apart.swap_remove(at), place);
        }
        apart.push(place);
    }
    if apart.len() > MOST {
        return apart.into_iter().reduce(around).into_iter().collect();
    }
    apart
}

fn meet(one: &Rect, other: &Rect) -> bool {
    !one.intersection(other).is_empty()
}

pub fn area(place: &Rect) -> f32 {
    place.width * place.height
}

/// The box around both.
fn around(one: Rect, other: Rect) -> Rect {
    let (x, y) = (one.x.min(other.x), one.y.min(other.y));
    let (right, bottom) = (one.right().max(other.right()), one.bottom().max(other.bottom()));
    Rect::new(x, y, right - x, bottom - y)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: Rect = Rect::new(0.0, 0.0, 1080.0, 2160.0);

    fn together(places: &[Rect]) -> Vec<Rect> {
        let mut places = gathered(places.iter().copied(), PAGE);
        places.sort_by(|one, other| one.y.total_cmp(&other.y).then(one.x.total_cmp(&other.x)));
        places
    }

    #[test]
    fn what_lies_over_a_list_at_its_ends_does_not_take_all_of_it() {
        let (top, foot) =
            (Rect::new(0.0, 0.0, 1080.0, 200.0), Rect::new(0.0, 1960.0, 1080.0, 200.0));
        let button = Rect::new(900.0, 1700.0, 150.0, 250.0);
        let places = together(&[top, button, foot]);
        assert_eq!(places.len(), 3, "{places:?}");
        assert!(places.iter().map(area).sum::<f32>() < 480_000.0, "{places:?}");
    }

    #[test]
    fn every_place_is_in_those_drawn_and_they_do_not_meet() {
        let mut at = 7u32;
        let mut next = |most: u32| {
            at = at.wrapping_mul(1_103_515_245).wrapping_add(12_345) % 0x8000_0000;
            (at >> 8) % most
        };
        for many in [1, 2, 5, 9, 31, 60, 400] {
            let places: Vec<Rect> = (0..many)
                .map(|_| (next(1000) as f32, next(2000) as f32, next(300) as f32, next(300) as f32))
                .map(|(x, y, width, height)| Rect::new(x + 0.5, y, width, height))
                .collect();
            let drawn = together(&places);
            assert!(!drawn.is_empty() && drawn.len() <= MOST, "{many}: {}", drawn.len());
            for (at, one) in drawn.iter().enumerate() {
                assert!(drawn[..at].iter().all(|other| !meet(one, other)), "{drawn:?}");
            }
            for place in places.iter().filter(|place| !place.is_empty()) {
                let corners = [(place.x, place.y), (place.right() - 0.1, place.bottom() - 0.1)];
                let held = |(x, y): &(f32, f32)| drawn.iter().any(|each| each.contains(*x, *y));
                let middle = (place.center_x(), place.center_y());
                let seen =
                    corners.into_iter().chain([middle]).filter(|(x, y)| PAGE.contains(*x, *y));
                assert!(seen.clone().all(|at| held(&at)), "{many}: {place:?}");
            }
        }
    }

    #[test]
    fn small_ones_side_by_side_are_drawn_as_one() {
        let row = |at: f32| Rect::new(20.0 + at * 60.0, 100.0, 40.0, 40.0);
        assert_eq!(together(&[row(0.0), row(1.0), row(2.0)]).len(), 1);
        assert_eq!(together(&[Rect::new(2000.0, 5.0, 10.0, 9.0)]), [], "off the page");
    }
}
