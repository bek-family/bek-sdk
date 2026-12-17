//! A whole screen as a card that moves: an app's opening and going, frame
//! by frame, which must each be worked out in a few milliseconds. What is
//! general is `bitmap`'s; this is one opaque picture, stretched, seen
//! through one rounded box, over an opaque canvas.

use std::ops::Range;

use crate::{Canvas, Rect, bands};

/// How much of 256 a part of 1 is.
const WHOLE: u32 = 256;
/// How many pixels are worked out at once.
const AT_ONCE: usize = 8;

/// Where a pixel of the canvas falls in a picture: the pixel before it, and
/// how much of the next it takes, of 256.
#[derive(Clone, Copy)]
struct Place {
    first: usize,
    part: u32,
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
        assert_eq!((self.width(), self.height()), (under.width(), under.height()));
        let card = if face.is_empty() { Rect::default() } else { card };
        let card = card.intersection(&self.bounds());
        let area = around(card, was.intersection(&self.bounds()));
        let stride = self.width() as usize * 4;
        let shown = Shown::new(picture, face, (card, radius), opacity.clamp(0.0, 1.0));
        let (top, left, right) = (area.start.1, area.start.0 * 4, area.end.0 * 4);
        let beneath = under.rgba();
        let rows = &mut self.rgba_mut()[top * stride..area.end.1 * stride];
        bands::each(rows, stride, |first, rows| {
            let mut mixed = vec![0u8; picture.width() as usize * 4];
            for (index, row) in rows.chunks_exact_mut(stride).enumerate() {
                let y = top + first + index;
                let beneath = &beneath[y * stride..][..stride];
                // What the card does not cover whole is first as under it.
                let solid = shown.solid(y);
                row[left..solid.start * 4].copy_from_slice(&beneath[left..solid.start * 4]);
                row[solid.end * 4..right].copy_from_slice(&beneath[solid.end * 4..right]);
                shown.draw(y, row.as_chunks_mut::<4>().0, solid, &mut mixed);
            }
        });
        card
    }

    /// `layer`, as wide as this canvas and transparent where it has nothing,
    /// laid over it `down` rows from where it is (up, when negative): what
    /// moves over the screen, worked out once. Whatever the clip.
    ///
    /// # Panics
    ///
    /// When the widths differ.
    pub fn lay(&mut self, layer: &Canvas, down: i32) {
        assert_eq!(self.width(), layer.width(), "a layer is as wide as what it is laid over");
        let stride = self.width() as usize * 4;
        let from = down.max(0) as usize;
        let until = (layer.height() as i32 + down).clamp(0, self.height() as i32) as usize;
        if from >= until {
            return;
        }
        let source = layer.rgba();
        bands::each(&mut self.rgba_mut()[from * stride..until * stride], stride, |first, rows| {
            for (index, row) in rows.chunks_exact_mut(stride).enumerate() {
                let y = (from + first + index) as i32 - down;
                let over = &source[y as usize * stride..][..stride];
                for (under, over) in
                    row.as_chunks_mut::<4>().0.iter_mut().zip(over.as_chunks::<4>().0)
                {
                    let through = 255 - u16::from(over[3]);
                    for (under, over) in under.iter_mut().zip(over) {
                        let left = (u16::from(*under) * through + 127) / 255;
                        *under = over.saturating_add(left as u8);
                    }
                }
            }
        });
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
    radius: f32,
    opacity: f32,
    /// The columns the card is in, and where each falls in the picture.
    columns: Range<usize>,
    places: Vec<Place>,
}

impl<'a> Shown<'a> {
    fn new(picture: &'a Canvas, face: Rect, (card, radius): (Rect, f32), opacity: f32) -> Self {
        let columns = card.x.floor() as usize..card.right().ceil() as usize;
        let across = picture.width() as f32 / face.width;
        let last = (picture.width() as usize).saturating_sub(2);
        let place = |x| place(x, face.x, across, picture.width(), last);
        let places = columns.clone().map(place).collect();
        Self { picture, face, card, radius, opacity, columns, places }
    }

    /// The pixels of the row `y` that show the picture and nothing else;
    /// when there are none, none where the card begins.
    fn solid(&self, y: usize) -> Range<usize> {
        let solid = Span::of(y, self.card, self.radius).solid();
        if self.opacity < 1.0 || self.card.is_empty() || solid.is_empty() {
            return self.columns.start..self.columns.start;
        }
        solid
    }

    /// The card's part of the row `y`, put in `pixels`, the canvas's row:
    /// the pixels `solid` as the picture has them, those beside them over
    /// what is there. `mixed` is room for a row of the picture.
    fn draw(&self, y: usize, pixels: &mut [[u8; 4]], solid: Range<usize>, mixed: &mut [u8]) {
        let span = Span::of(y, self.card, self.radius);
        if self.card.is_empty() || span.tall <= 0.0 {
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
fn place(at: usize, start: f32, step: f32, count: u32, last: usize) -> Place {
    let place = ((at as f32 + 0.5 - start) * step - 0.5).clamp(0.0, count as f32 - 1.0);
    let first = (place as usize).min(last);
    Place { first, part: ((place - first as f32) * WHOLE as f32) as u32 }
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
fn mix_rows(mixed: &mut [u8], above: &[u8], below: &[u8], part: u32) {
    let (below_part, above_part) = (part as u16, (WHOLE - part) as u16);
    for (mixed, (above, below)) in mixed.iter_mut().zip(above.iter().zip(below)) {
        *mixed = ((u16::from(*above) * above_part + u16::from(*below) * below_part) >> 8) as u8;
    }
}

/// The pixel of a row at a place between two, worked out two channels at a
/// time.
#[inline]
fn taken(row: &[[u8; 4]], place: Place) -> [u8; 4] {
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
fn taken_at_once(row: &[[u8; 4]], places: &[Place; AT_ONCE]) -> [[u8; 4]; AT_ONCE] {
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

/// What of a row a rounded box covers: from where to where, to parts of a
/// pixel, and how much of the row's height.
struct Span {
    left: f32,
    right: f32,
    tall: f32,
}

impl Span {
    fn of(y: usize, card: Rect, radius: f32) -> Self {
        let middle = y as f32 + 0.5;
        let radius = radius.min(card.width / 2.0).min(card.height / 2.0);
        // How far into a corner's height the row is.
        let into = (card.y + radius - middle).max(middle - (card.bottom() - radius)).max(0.0);
        let inset = radius - (radius * radius - into.min(radius).powi(2)).max(0.0).sqrt();
        let tall = (card.bottom().min(y as f32 + 1.0) - card.y.max(y as f32)).clamp(0.0, 1.0);
        Self { left: card.x + inset, right: card.right() - inset, tall }
    }

    /// The pixels it covers whole.
    fn solid(&self) -> Range<usize> {
        let whole = self.left.ceil().max(0.0) as usize..self.right.floor().max(0.0) as usize;
        if self.tall < 1.0 || whole.is_empty() { 0..0 } else { whole }
    }

    /// How much of the pixel `x` it covers, 0 to 1.
    fn covers(&self, x: usize) -> f32 {
        let x = x as f32;
        ((self.right.min(x + 1.0) - self.left.max(x)).clamp(0.0, 1.0)) * self.tall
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
    fn a_layer_covers_where_it_has_something_as_far_down_as_it_is_moved() {
        let mut layer = Canvas::new(8, 8);
        layer.fill(Rect::new(2.0, 0.0, 4.0, 4.0), 0.0, Color::argb(0x80_FF_FF_FF));
        let mut canvas = plain(8, 8, Color::BLACK);
        canvas.lay(&layer, 3);
        assert_eq!(canvas.pixel(3, 2), Some(Color::BLACK));
        assert_eq!(canvas.pixel(3, 3).map(|color| color.red), Some(0x80));
        assert_eq!(canvas.pixel(0, 4), Some(Color::BLACK));
        let mut up = plain(8, 8, Color::BLACK);
        up.lay(&layer, -2);
        assert_eq!(up.pixel(3, 1).map(|color| color.red), Some(0x80));
        assert_eq!(up.pixel(3, 2), Some(Color::BLACK));
        up.lay(&layer, -9);
        up.lay(&layer, 9);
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
