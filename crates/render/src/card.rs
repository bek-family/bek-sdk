//! A whole screen as a card that moves: an app's opening and going, frame
//! by frame, which must each be worked out in a few milliseconds. What is
//! general is `bitmap`'s; this is one opaque picture, stretched, seen
//! through one rounded box, over an opaque canvas.

use std::ops::Range;

use crate::span::Span;
use crate::{Canvas, Corners, Rect, bands};

/// How much of 256 a part of 1 is.
const WHOLE: u32 = 256;
/// How many pixels are worked out at once.
pub(crate) const AT_ONCE: usize = 8;

/// Where a pixel of the canvas falls in a picture: the pixel before it, and
/// how much of the next it takes, of 256.
#[derive(Clone, Copy)]
pub(crate) struct Place {
    pub first: usize,
    pub part: u32,
}

/// A picture, opaque, seen through a rounded box: one of the screens
/// `Canvas::draw_cards` draws.
#[derive(Clone, Copy)]
pub struct Card<'a> {
    pub picture: &'a Canvas,
    /// Where the whole picture is stretched over, in the canvas's pixels.
    pub face: Rect,
    /// The box that shows its part of it, and its corners' radius.
    pub shape: (Rect, f32),
    /// How much of it there is, 0 to 1.
    pub opacity: f32,
}

impl Canvas {
    /// `picture`, opaque, stretched over `face`, where `card`, a box with
    /// corners of `radius`, shows it, `opacity` of it (0 to 1); around it
    /// `under`, as large as this canvas, which this one is already but in
    /// `was`, where the card was last. Whatever the clip. The box in which
    /// it is now otherwise than `under`, for the next card; what changed is
    /// in that and `was`.
    ///
    /// # Panics
    ///
    /// When `under` is of another size.
    pub fn draw_card(
        &mut self,
        (under, was): (&Canvas, Rect),
        picture: &Canvas,
        face: Rect,
        (card, radius): (Rect, f32),
        opacity: f32,
    ) -> Rect {
        let shape = (card, radius);
        self.draw_cards((under, was), &[Card { picture, face, shape, opacity }])
    }

    /// As `draw_card`, of several `cards`, each over those before it: the
    /// box they are all in.
    ///
    /// # Panics
    ///
    /// When `under` is of another size.
    pub fn draw_cards(&mut self, (under, was): (&Canvas, Rect), cards: &[Card<'_>]) -> Rect {
        assert_eq!((self.width(), self.height()), (under.width(), under.height()));
        let bounds = self.bounds();
        let shown: Vec<Shown<'_>> = cards.iter().map(|card| Shown::new(card, bounds)).collect();
        let boxes = shown.iter().map(|shown| shown.card.intersection(&bounds));
        let drawn = boxes.fold(Rect::default(), rect_around);
        let area = around(drawn, was.intersection(&bounds));
        let stride = self.width() as usize * 4;
        let (top, left, right) = (area.start.1, area.start.0 * 4, area.end.0 * 4);
        let beneath = under.rgba();
        let widest = cards.iter().map(|card| card.picture.width()).max().unwrap_or(0);
        let rows = &mut self.rgba_mut()[top * stride..area.end.1 * stride];
        bands::each(rows, stride, |first, rows| {
            let mut mixed = vec![0u8; widest as usize * 4];
            for (index, row) in rows.chunks_exact_mut(stride).enumerate() {
                let y = top + first + index;
                let beneath = &beneath[y * stride..][..stride];
                // What the first does not cover whole is first as under it.
                let solid = shown.first().map_or(0..0, |shown| shown.solid(y));
                if solid.is_empty() {
                    row[left..right].copy_from_slice(&beneath[left..right]);
                } else {
                    let (from, to) = (solid.start * 4, solid.end * 4);
                    row[left..from].copy_from_slice(&beneath[left..from]);
                    row[to..right].copy_from_slice(&beneath[to..right]);
                }
                for shown in &shown {
                    let line = &mut mixed[..shown.picture.width() as usize * 4];
                    shown.draw(y, row.as_chunks_mut::<4>().0, shown.solid(y), line);
                }
            }
        });
        drawn
    }

    /// This picture, opaque, stretched over `face`, as a card of `size` with
    /// corners of `radius` shows it: transparent where those leave it out.
    ///
    /// # Panics
    ///
    /// When either side is 0.
    #[must_use]
    pub fn as_card(&self, face: Rect, size: (u32, u32), radius: f32) -> Canvas {
        let mut card = Canvas::new(size.0, size.1);
        let (whole, stride) = (card.bounds(), size.0 as usize * 4);
        let shape = (whole, radius);
        let shown = Shown::new(&Card { picture: self, face, shape, opacity: 1.0 }, whole);
        bands::each(card.rgba_mut(), stride, |first, rows| {
            let mut mixed = vec![0u8; self.width() as usize * 4];
            for (index, row) in rows.chunks_exact_mut(stride).enumerate() {
                let y = first + index;
                shown.draw(y, row.as_chunks_mut::<4>().0, shown.solid(y), &mut mixed);
            }
        });
        card
    }

    /// The picture as small as `size`, each of its pixels the mean of those
    /// it stands for: smaller than half, stretching would skip some.
    ///
    /// # Panics
    ///
    /// When either side is 0.
    #[must_use]
    pub fn shrunk(&self, size: (u32, u32)) -> Canvas {
        let mut small = Canvas::new(size.0, size.1);
        let (width, height) = (self.width() as usize, self.height() as usize);
        let span = |index: usize, count: usize, of: usize| {
            let from = index * of / count;
            from..((index + 1) * of / count).max(from + 1).min(of)
        };
        let (out_width, out_height) = (size.0 as usize, size.1 as usize);
        let source = self.rgba();
        for (y, row) in small.rgba_mut().chunks_exact_mut(out_width * 4).enumerate() {
            let rows = span(y, out_height, height);
            for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let columns = span(x, out_width, width);
                let mut sums = [0u32; 4];
                for row in rows.clone() {
                    let cells = &source[(row * width + columns.start) * 4..][..columns.len() * 4];
                    for cell in cells.as_chunks::<4>().0 {
                        for (sum, channel) in sums.iter_mut().zip(cell) {
                            *sum += u32::from(*channel);
                        }
                    }
                }
                let count = (rows.len() * columns.len()) as u32;
                *pixel = sums.map(|sum| ((sum + count / 2) / count) as u8);
            }
        }
        small
    }
}

/// A card, and the picture it shows, as they are in one frame.
struct Shown<'a> {
    picture: &'a Canvas,
    face: Rect,
    card: Rect,
    corners: Corners,
    opacity: f32,
    /// The columns the card is in, and where each falls in the picture.
    columns: Range<usize>,
    places: Vec<Place>,
}

impl<'a> Shown<'a> {
    /// `card` on a canvas of `bounds`, which may leave out some of it.
    fn new(card: &Card<'a>, bounds: Rect) -> Self {
        let Card { picture, face, shape: (card, radius), opacity } = *card;
        let seen = if face.is_empty() { Rect::default() } else { card.intersection(&bounds) };
        let card = if seen.is_empty() { Rect::default() } else { card };
        let columns = seen.x.floor() as usize..seen.right().ceil() as usize;
        let across = picture.width() as f32 / face.width;
        let last = (picture.width() as usize).saturating_sub(2);
        let place = |x| place(x, face.x, across, picture.width(), last);
        let places = columns.clone().map(place).collect();
        let (corners, opacity) = (Corners::all(radius), opacity.clamp(0.0, 1.0));
        Self { picture, face, card, corners, opacity, columns, places }
    }

    /// The pixels of the row `y`, of the canvas's, that show the picture and
    /// nothing else; when there are none, none where the card begins.
    fn solid(&self, y: usize) -> Range<usize> {
        let none = self.columns.start..self.columns.start;
        if self.opacity < 1.0 || self.card.is_empty() {
            return none;
        }
        let solid = Span::of(y, self.card, self.corners).solid();
        let solid = solid.start.max(self.columns.start)..solid.end.min(self.columns.end);
        if solid.is_empty() { none } else { solid }
    }

    /// The card's part of the row `y`, put in `pixels`, the canvas's row:
    /// the pixels `solid` as the picture has them, those beside them over
    /// what is there. `mixed` is room for a row of the picture.
    fn draw(&self, y: usize, pixels: &mut [[u8; 4]], solid: Range<usize>, mixed: &mut [u8]) {
        let span = Span::of(y, self.card, self.corners);
        if self.card.is_empty() || span.is_empty() {
            return;
        }
        let (height, stride) = (self.picture.height() as usize, mixed.len());
        let down = height as f32 / self.face.height;
        let at = place(y, self.face.y, down, height as u32, height - 1);
        let source = self.picture.rgba();
        let above = &source[at.first * stride..][..stride];
        let line = if at.part == 0 {
            above
        } else {
            let below = &source[(at.first + 1).min(height - 1) * stride..][..stride];
            let used = self.used();
            mix_rows(&mut mixed[used.clone()], &above[used.clone()], &below[used], at.part);
            mixed
        };
        let line = line.as_chunks::<4>().0;
        let first = self.columns.start;
        for x in (first..solid.start).chain(solid.end..self.columns.end) {
            let covered = span.covers(x) * self.opacity;
            if covered > 0.0 {
                put(&mut pixels[x], taken(line, self.places[x - first]), covered);
            }
        }
        let places = &self.places[solid.start - first..solid.end - first];
        let (many, rest) = pixels[solid].as_chunks_mut::<AT_ONCE>();
        let (many_places, rest_places) = places.as_chunks::<AT_ONCE>();
        for (pixels, places) in many.iter_mut().zip(many_places) {
            *pixels = taken_at_once(line, places);
        }
        for (pixel, place) in rest.iter_mut().zip(rest_places) {
            *pixel = taken(line, *place);
        }
    }

    /// The bytes of a row of the picture that the card shows.
    fn used(&self) -> Range<usize> {
        let first = self.places.first().map_or(0, |place| place.first);
        let last = self.places.last().map_or(0, |place| place.first + 2);
        first * 4..last.min(self.picture.width() as usize) * 4
    }
}

/// Where the canvas's pixel `at` falls in a picture of `count` pixels that
/// begins at `start` and is `step` of its pixels a pixel of the canvas: in
/// the one before, all of the next, rather than after `last`.
pub(crate) fn place(at: usize, start: f32, step: f32, count: u32, last: usize) -> Place {
    let place = ((at as f32 + 0.5 - start) * step - 0.5).clamp(0.0, count as f32 - 1.0);
    let first = (place as usize).min(last);
    Place { first, part: ((place - first as f32) * WHOLE as f32) as u32 }
}

/// The box around both, either of which may be empty.
fn rect_around(one: Rect, other: Rect) -> Rect {
    if one.is_empty() || other.is_empty() {
        return if one.is_empty() { other } else { one };
    }
    let (x, y) = (one.x.min(other.x), one.y.min(other.y));
    let (right, bottom) = (one.right().max(other.right()), one.bottom().max(other.bottom()));
    Rect::new(x, y, right - x, bottom - y)
}

/// The canvas's whole pixels around both boxes, either of which may be
/// empty: the first column and row, and those after the last.
fn around(one: Rect, other: Rect) -> Range<(usize, usize)> {
    let boxes = [one, other].into_iter().filter(|rect| !rect.is_empty());
    let ends = boxes.map(|rect| {
        let start = (rect.x.floor() as usize, rect.y.floor() as usize);
        start..(rect.right().ceil() as usize, rect.bottom().ceil() as usize)
    });
    let both = ends.reduce(|one, other| {
        let start = (one.start.0.min(other.start.0), one.start.1.min(other.start.1));
        start..(one.end.0.max(other.end.0), one.end.1.max(other.end.1))
    });
    both.unwrap_or((0, 0)..(0, 0))
}

/// Two rows mixed, `part` of 256 the second.
pub(crate) fn mix_rows(mixed: &mut [u8], above: &[u8], below: &[u8], part: u32) {
    let (below_part, above_part) = (part as u16, (WHOLE - part) as u16);
    for (mixed, (above, below)) in mixed.iter_mut().zip(above.iter().zip(below)) {
        *mixed = ((u16::from(*above) * above_part + u16::from(*below) * below_part) >> 8) as u8;
    }
}

/// The pixel of a row at a place between two, worked out two channels at a
/// time.
#[inline]
pub(crate) fn taken(row: &[[u8; 4]], place: Place) -> [u8; 4] {
    const PAIR: u32 = 0x00FF_00FF;
    let two = row.get(place.first..place.first + 2);
    let [first, next] = two.map_or([row[place.first]; 2], |two| [two[0], two[1]]);
    let (first, next) = (u32::from_le_bytes(first), u32::from_le_bytes(next));
    let (a, b) = (WHOLE - place.part, place.part);
    let low = (((first & PAIR) * a + (next & PAIR) * b) >> 8) & PAIR;
    let high = (((first >> 8) & PAIR) * a + ((next >> 8) & PAIR) * b) & !PAIR;
    (low | high).to_le_bytes()
}

/// As `taken`, of several places: each step of the work done for all of them
/// before the next, as the processor does several alike at once.
#[inline]
pub(crate) fn taken_at_once(row: &[[u8; 4]], places: &[Place; AT_ONCE]) -> [[u8; 4]; AT_ONCE] {
    const PAIR: u32 = 0x00FF_00FF;
    let two = places.map(|place| {
        let two = row.get(place.first..place.first + 2);
        two.map_or([row[place.first]; 2], |two| [two[0], two[1]]).map(u32::from_le_bytes)
    });
    let part = places.map(|place| place.part);
    let mut mixed = [0u32; AT_ONCE];
    for ((mixed, [first, next]), part) in mixed.iter_mut().zip(two).zip(part) {
        let (a, b) = (WHOLE - part, part);
        let low = (((first & PAIR) * a + (next & PAIR) * b) >> 8) & PAIR;
        let high = (((first >> 8) & PAIR) * a + ((next >> 8) & PAIR) * b) & !PAIR;
        *mixed = low | high;
    }
    mixed.map(u32::to_le_bytes)
}

/// A pixel over another, `covered` of it.
fn put(under: &mut [u8; 4], over: [u8; 4], covered: f32) {
    if covered >= 1.0 {
        *under = over;
        return;
    }
    let part = (covered * WHOLE as f32) as u32;
    for (under, over) in under.iter_mut().zip(over) {
        *under = ((u32::from(*under) * (WHOLE - part) + u32::from(over) * part) >> 8) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Color;

    fn plain(width: u32, height: u32, color: Color) -> Canvas {
        let mut canvas = Canvas::new(width, height);
        canvas.clear(color);
        canvas
    }

    #[test]
    fn a_card_shows_its_picture_within_its_round_corners_only() {
        let mut canvas = plain(100, 100, Color::BLACK);
        let picture = plain(50, 50, Color::WHITE);
        let card = Rect::new(20.0, 20.0, 60.0, 60.0);
        let under = plain(100, 100, Color::BLACK);
        canvas.draw_card((&under, canvas.bounds()), &picture, card, (card, 20.0), 1.0);
        assert_eq!(canvas.pixel(50, 50), Some(Color::WHITE));
        assert_eq!(canvas.pixel(50, 20), Some(Color::WHITE), "its top side");
        for corner in [(20, 20), (79, 20), (20, 79), (79, 79), (19, 50), (80, 50)] {
            assert_eq!(canvas.pixel(corner.0, corner.1), Some(Color::BLACK), "{corner:?}");
        }
    }

    #[test]
    fn a_picture_its_own_size_is_drawn_as_it_is() {
        let mut picture = Canvas::new(64, 48);
        picture.shade_each(|x, y| Color::rgb((x * 3) << 16 | (y * 5) << 8 | (x + y)));
        let mut canvas = plain(64, 48, Color::BLACK);
        let whole = canvas.bounds();
        let under = plain(64, 48, Color::BLACK);
        canvas.draw_card((&under, whole), &picture, whole, (whole, 0.0), 1.0);
        assert_eq!(canvas.rgba(), picture.rgba());
    }

    #[test]
    fn a_card_that_moves_leaves_what_was_under_it() {
        let mut under = Canvas::new(90, 70);
        under.shade_each(|x, y| Color::rgb(((x * 2) << 16) | ((y * 3) << 8)));
        let mut picture = Canvas::new(45, 35);
        picture.shade_each(|x, y| Color::rgb(((y * 7) << 16) | (x * 5)));
        let boxes = [(10.3, 8.0, 20.0, 18.5), (3.0, 4.4, 60.2, 50.0), (30.5, 20.0, 9.0, 12.0)];
        let (mut moved, mut was) = (under.cropped(under.bounds()).unwrap(), Rect::default());
        for (x, y, width, height) in boxes {
            let card = Rect::new(x, y, width, height);
            let face = card.outset(3.0);
            was = moved.draw_card((&under, was), &picture, face, (card, 6.0), 1.0);
            let mut alone = under.cropped(under.bounds()).unwrap();
            alone.draw_card((&under, under.bounds()), &picture, face, (card, 6.0), 1.0);
            assert!(moved.rgba() == alone.rgba(), "at {card:?}");
        }
    }

    #[test]
    fn a_card_partly_off_the_canvas_is_cut_by_it_not_rounded() {
        let mut canvas = plain(100, 100, Color::BLACK);
        let (picture, under) = (plain(50, 50, Color::WHITE), plain(100, 100, Color::BLACK));
        let card = Rect::new(-40.0, 20.0, 80.0, 60.0);
        let whole = canvas.bounds();
        let drawn = canvas.draw_card((&under, whole), &picture, card, (card, 20.0), 1.0);
        assert_eq!(drawn, Rect::new(0.0, 20.0, 40.0, 60.0));
        assert_eq!(canvas.pixel(0, 20), Some(Color::WHITE), "where the canvas cuts it");
        assert_eq!(canvas.pixel(39, 20), Some(Color::BLACK), "its own corner");
        let gone = Rect::new(-90.0, 20.0, 80.0, 60.0);
        let left = canvas.draw_card((&under, drawn), &picture, gone, (gone, 20.0), 1.0);
        assert!(left.is_empty() && canvas.rgba() == under.rgba(), "it is off the canvas");
    }

    #[test]
    fn two_cards_side_by_side_move_together_and_leave_what_was_under_them() {
        let mut under = Canvas::new(90, 70);
        under.shade_each(|x, y| Color::rgb(((x * 2) << 16) | ((y * 3) << 8)));
        let (white, black) = (plain(45, 35, Color::WHITE), plain(30, 20, Color::BLACK));
        let of = |picture, x| {
            let face = Rect::new(x, 10.0, 60.0, 50.0);
            Card { picture, face, shape: (face, 8.0), opacity: 1.0 }
        };
        let (mut moved, mut was) = (under.cropped(under.bounds()).unwrap(), under.bounds());
        for x in [0.0, 21.5, 47.0, 3.25] {
            let cards = [of(&white, x), of(&black, x - 66.0)];
            was = moved.draw_cards((&under, was), &cards);
            let mut alone = under.cropped(under.bounds()).unwrap();
            alone.draw_cards((&under, under.bounds()), &cards);
            assert!(moved.rgba() == alone.rgba(), "at {x}");
        }
    }

    #[test]
    fn a_fading_card_lets_through_what_is_under_it() {
        let mut canvas = plain(40, 40, Color::BLACK);
        let picture = plain(40, 40, Color::WHITE);
        let whole = canvas.bounds();
        let under = plain(40, 40, Color::BLACK);
        canvas.draw_card((&under, whole), &picture, whole, (whole, 0.0), 0.5);
        let middle = canvas.pixel(20, 20).unwrap().red;
        assert!((120..=135).contains(&middle), "{middle}");
    }

    #[test]
    fn a_picture_made_a_card_is_round_at_its_corners_and_shows_its_part() {
        let mut picture = Canvas::new(60, 80);
        picture.shade_each(|_, y| if y < 40 { Color::BLACK } else { Color::WHITE });
        // Its lower half, half as large.
        let card = picture.as_card(Rect::new(0.0, -20.0, 30.0, 40.0), (30, 20), 8.0);
        assert_eq!(card.pixel(15, 10), Some(Color::WHITE));
        assert_eq!(&card.rgba()[..4], [0, 0, 0, 0], "its corner is clear");
        assert_eq!(card.pixel(15, 0), Some(Color::WHITE), "its top side");
    }

    #[test]
    fn a_shrunk_picture_is_the_mean_of_what_it_stands_for() {
        let mut lines = Canvas::new(64, 64);
        lines.shade_each(|x, _| if x % 2 == 0 { Color::WHITE } else { Color::BLACK });
        let small = lines.shrunk((16, 8));
        assert_eq!((small.width(), small.height()), (16, 8));
        assert!(small.rgba().as_chunks::<4>().0.iter().all(|pixel| pixel[0] == 128));
    }
}
