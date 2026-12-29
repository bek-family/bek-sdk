//! Pictures that move, each of their moments made a picture: drawings
//! (Lottie), GIFs and `WebP`s, as messengers send them. A [`Player`] is asked
//! for the moment it is at, whenever that is: one asked late goes on from
//! where it should be by then. The frames of one that begins again are kept
//! once they were drawn, made small, so that it is drawn once and shown for
//! as long as it is looked at.

mod lottie;
mod reel;

pub use lottie::Drawing;
use reel::Reel;

/// How long a frame of a drawing is shown, in ms, about.
const STEP: u32 = 33;
/// The most pixels of a picture that is read.
pub const LARGEST: u32 = 4 << 20;
/// How many frames of a picture asked late are passed over at once; past
/// them it goes on as if it had been asked in time.
const PASSED: usize = 8;

/// How long it moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Manner {
    /// It begins again after its end.
    Ever,
    /// Once: then it rests as it began.
    Once,
    /// Not at all: it is as it begins.
    Still,
}

/// A moment of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// Its pixels, red, green, blue and opacity, premultiplied, a row after
    /// another.
    pub pixels: Vec<u8>,
    /// In how many ms another is due; none once it rests.
    pub next: Option<u32>,
}

/// How large the pictures of `bytes` are, a drawing's `side` pixels a side;
/// none for what is none of the kinds there are, or is too large. The bytes
/// of a drawing are not looked through for this.
#[must_use]
pub fn sides(bytes: &[u8], side: u32) -> Option<(u32, u32)> {
    let sides = if bytes.starts_with(b"GIF8") {
        let side = |at: usize| Some(u16::from_le_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]));
        (side(6)?.into(), side(8)?.into())
    } else if bytes.trim_ascii_start().starts_with(b"{") {
        (side, side)
    } else {
        image_webp::WebPDecoder::new(std::io::Cursor::new(bytes)).ok()?.dimensions()
    };
    let many = u64::from(sides.0) * u64::from(sides.1);
    (1..=u64::from(LARGEST)).contains(&many).then_some(sides)
}

/// One of them, played.
pub struct Player {
    sides: (u32, u32),
    manner: Manner,
    source: Source,
    kept: Vec<Option<Vec<u8>>>,
    /// How many bytes the frames kept are.
    held: usize,
}

enum Source {
    /// A drawing, and how far into it is now, in ms.
    Drawing(Box<Drawing>, u32),
    Reel(Box<Frames>),
}

/// A reel, and where it is.
struct Frames {
    /// None once all of its frames are kept.
    reel: Option<Reel>,
    /// How long each of those read lasts, and whether they are all.
    lasts: Vec<u32>,
    whole: bool,
    /// Which one it is at, once it is at any, and how long that is shown yet.
    at: Option<usize>,
    left: u32,
}

impl Player {
    /// The one `bytes` are, a drawing to be drawn `side` pixels a side;
    /// none for what cannot be read.
    #[must_use]
    pub fn open(bytes: Vec<u8>, side: u32, manner: Manner) -> Option<Self> {
        let sides = sides(&bytes, side)?;
        let source = if bytes.trim_ascii_start().starts_with(b"{") {
            Source::Drawing(Box::new(Drawing::read(&bytes)?), 0)
        } else {
            let reel = Some(Reel::read(bytes)?);
            let frames = Frames { reel, lasts: Vec::new(), whole: false, at: None, left: 0 };
            Source::Reel(Box::new(frames))
        };
        Some(Self { sides, manner, source, kept: Vec::new(), held: 0 })
    }

    /// How many bytes of the room given to [`Player::on`] it holds.
    #[must_use]
    pub fn held(&self) -> usize {
        self.held
    }

    /// It `ms` on from where it was, at first where it begins: `room` is
    /// how many bytes of frames may be kept yet, and what it keeps is taken
    /// of it. None when it cannot be drawn.
    pub fn on(&mut self, ms: u32, room: &mut usize) -> Option<Frame> {
        let (width, height) = self.sides;
        let mut keep = Keep {
            frames: &mut self.kept,
            held: &mut self.held,
            room: if self.manner == Manner::Ever { room } else { &mut 0 },
        };
        let (pixels, next) = match &mut self.source {
            Source::Drawing(drawing, at) => {
                moment(drawing, (at, ms), (width, self.manner), &mut keep)?
            }
            Source::Reel(frames) => frames.on(ms, self.manner, &mut keep)?,
        };
        Some(Frame { width, height, pixels, next })
    }
}

/// A drawing's frame `ms` after the one `at` which it was, and how long that
/// is shown.
fn moment(
    drawing: &Drawing,
    (at, ms): (&mut u32, u32),
    (side, manner): (u32, Manner),
    keep: &mut Keep<'_>,
) -> Option<(Vec<u8>, Option<u32>)> {
    let lasts = drawing.lasts().max(1);
    let gone = at.saturating_add(ms);
    if manner == Manner::Still || (manner == Manner::Once && gone >= lasts) {
        return Some((drawing.at(0, side)?, None));
    }
    *at = gone % lasts;
    let count = (lasts / STEP).max(1);
    let index = u64::from(*at) * u64::from(count) / u64::from(lasts);
    let begins = |index: u64| (index * u64::from(lasts)).div_ceil(u64::from(count)) as u32;
    let next = Some(begins(index + 1) - *at);
    let pixels = match keep.get(index as usize) {
        Some(pixels) => pixels,
        None => keep.put(index as usize, drawing.at(begins(index), side)?),
    };
    Some((pixels, next))
}

impl Frames {
    /// The same of a reel.
    fn on(
        &mut self,
        ms: u32,
        manner: Manner,
        keep: &mut Keep<'_>,
    ) -> Option<(Vec<u8>, Option<u32>)> {
        let (mut ms, mut passed) = (ms, 0);
        while self.at.is_none() || ms >= self.left {
            ms = if passed < PASSED { ms.saturating_sub(self.left) } else { 0 };
            passed += 1;
            if !self.go_on(manner, keep)? {
                break;
            }
        }
        let at = self.at?;
        self.left = self.left.saturating_sub(ms);
        let pixels = match &self.reel {
            Some(reel) => premultiplied(reel.pixels.clone()),
            None => keep.get(at)?,
        };
        let ends = manner == Manner::Still || (self.whole && self.lasts.len() == 1);
        let rests = ends || (manner == Manner::Once && self.whole);
        Some((pixels, (!rests).then_some(self.left.max(1))))
    }

    /// The next frame there; whether another may follow it now. None when
    /// it cannot be read.
    fn go_on(&mut self, manner: Manner, keep: &mut Keep<'_>) -> Option<bool> {
        let next = self.at.map_or(0, |at| at + 1);
        let Some(reel) = &mut self.reel else {
            let next = next % self.lasts.len();
            (self.at, self.left) = (Some(next), *self.lasts.get(next)?);
            return Some(true);
        };
        if let Some(lasts) = if reel.is_still() && next > 0 { None } else { reel.next() } {
            if !self.whole {
                self.lasts.push(lasts);
                keep.put_copy(next, &reel.pixels);
                self.whole = reel.is_still();
            }
            (self.at, self.left) = (Some(next), lasts);
            return Some(manner != Manner::Still);
        }
        // It is over: what is there has been read whole.
        self.whole = true;
        if self.at.is_none() || !reel.rewind() {
            return None;
        }
        let all = manner == Manner::Ever && keep.has(self.lasts.len());
        self.left = reel.next().filter(|_| !all).unwrap_or(self.lasts[0]);
        self.at = Some(0);
        if all {
            self.reel = None;
        }
        Some(manner == Manner::Ever && self.lasts.len() > 1)
    }
}

/// The frames of one kept as they are drawn, as long as there is room.
struct Keep<'a> {
    frames: &'a mut Vec<Option<Vec<u8>>>,
    held: &'a mut usize,
    room: &'a mut usize,
}

impl Keep<'_> {
    fn get(&self, index: usize) -> Option<Vec<u8>> {
        let kept = self.frames.get(index)?.as_ref()?;
        lz4_flex::decompress_size_prepended(kept).ok()
    }

    /// Whether the first `count` are all kept.
    fn has(&self, count: usize) -> bool {
        self.frames.len() >= count && self.frames[..count].iter().all(Option::is_some)
    }

    fn put(&mut self, index: usize, pixels: Vec<u8>) -> Vec<u8> {
        if *self.room > 0 {
            let small = lz4_flex::compress_prepend_size(&pixels);
            if small.len() <= *self.room {
                *self.room -= small.len();
                *self.held += small.len();
                if self.frames.len() <= index {
                    self.frames.resize(index + 1, None);
                }
                self.frames[index] = Some(small);
            }
        }
        pixels
    }

    /// The same of pixels that are not premultiplied.
    fn put_copy(&mut self, index: usize, pixels: &[u8]) {
        if *self.room > 0 {
            self.put(index, premultiplied(pixels.to_vec()));
        }
    }
}

fn premultiplied(mut pixels: Vec<u8>) -> Vec<u8> {
    for pixel in pixels.as_chunks_mut::<4>().0.iter_mut().filter(|pixel| pixel[3] < u8::MAX) {
        let alpha = u16::from(pixel[3]);
        for channel in &mut pixel[..3] {
            *channel = ((u16::from(*channel) * alpha + 127) / 255) as u8;
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use gif::DisposalMethod;

    use super::*;
    use crate::reel::tests::frames;

    const DOT: &str = r#"{"w":10,"h":10,"fr":30,"ip":0,"op":30,"layers":[{"ty":4,"ip":0,"op":30,
        "ks":{"p":{"k":[{"t":0,"s":[2,5],"o":{"x":0.3,"y":0.3},"i":{"x":0.7,"y":0.7}},
        {"t":30,"s":[8,5]}]}},"shapes":[{"ty":"rc","p":{"k":[0,0]},"s":{"k":[4,4]}},
        {"ty":"fl","c":{"k":[1,0,0,1]},"o":{"k":100}}]}]}"#;

    fn drawing(manner: Manner) -> Player {
        Player::open(DOT.into(), 20, manner).unwrap()
    }

    #[test]
    fn a_drawing_goes_on_by_time_and_its_second_round_is_kept() {
        let (mut player, mut room) = (drawing(Manner::Ever), 1 << 20);
        let mut first = Vec::new();
        let mut on = 0;
        for _ in 0..30 {
            let frame = player.on(on, &mut room).unwrap();
            on = frame.next.unwrap();
            first.push(frame);
        }
        assert_eq!((first[0].width, first[0].height), (20, 20));
        assert!(first.windows(2).any(|pair| pair[0].pixels != pair[1].pixels), "it moves");
        assert_eq!(first.iter().filter_map(|frame| frame.next).sum::<u32>(), 1000);
        assert!(player.held() > 0 && player.held() + room == 1 << 20);
        let held = player.held();
        let again = player.on(on, &mut room).unwrap();
        assert_eq!((again, player.held()), (first[0].clone(), held));
        let late = player.on(2000 + 10 * 33, &mut room).unwrap();
        assert_eq!(late.pixels, first[9].pixels, "what it is late for is passed over");
    }

    #[test]
    fn played_once_it_ends_as_it_began_and_a_still_one_is_that_from_the_first() {
        let mut room = 1 << 20;
        let began = drawing(Manner::Ever).on(0, &mut room).unwrap().pixels;
        let mut once = drawing(Manner::Once);
        assert!(once.on(0, &mut room).unwrap().next.is_some());
        assert_ne!(once.on(500, &mut room).unwrap().pixels, began);
        let end = once.on(500, &mut room).unwrap();
        assert_eq!((end.next, &end.pixels), (None, &began));
        let still = drawing(Manner::Still).on(0, &mut room).unwrap();
        assert_eq!((still.next, still.pixels), (None, began));
        assert_eq!(once.held(), 0, "it does not begin again");
    }

    #[test]
    fn a_gif_goes_round_by_what_is_kept_or_without() {
        for (mut room, keeps) in [(1 << 20, true), (0, false)] {
            let bytes = frames(DisposalMethod::Keep, 2);
            let mut player = Player::open(bytes, 0, Manner::Ever).unwrap();
            let mut seen = Vec::new();
            let mut on = 0;
            for _ in 0..7 {
                let frame = player.on(on, &mut room).unwrap();
                on = frame.next.unwrap();
                seen.push(frame);
            }
            assert_eq!(seen[..3], seen[3..6], "{keeps}");
            assert_ne!(seen[0].pixels, seen[1].pixels);
            assert_eq!(player.held() > 0, keeps);
            let Source::Reel(frames) = &player.source else { panic!("a reel") };
            assert_eq!(frames.reel.is_none(), keeps, "nothing is read any more");
            // Half of its own and all of the next one's time: the one after.
            let late = player.on(50 + 100, &mut room).unwrap();
            assert_eq!((late.pixels, late.next), (seen[1].pixels.clone(), Some(50)));
        }
    }

    #[test]
    fn a_gif_played_once_rests_at_its_first_frame() {
        let mut room = 0;
        let mut player = Player::open(frames(DisposalMethod::Keep, 1), 0, Manner::Once).unwrap();
        let first = player.on(0, &mut room).unwrap();
        assert_eq!(player.on(100, &mut room).unwrap().next, Some(100));
        let last = player.on(100, &mut room).unwrap();
        assert_eq!((last.next, last.pixels), (None, first.pixels));
    }

    #[test]
    fn sides_are_told_before_anything_is_drawn() {
        assert_eq!(sides(&frames(DisposalMethod::Keep, 1), 9), Some((2, 1)));
        assert_eq!(sides(b" {}", 160), Some((160, 160)));
        assert_eq!(sides(b"{}", 5000), None, "too large");
        for not in [&b""[..], b"GIF89a\x01\x00\x00\x00", b"RIFF"] {
            assert_eq!(sides(not, 9), None);
        }
        assert!(Player::open(b"{}".to_vec(), 9, Manner::Ever).is_none());
    }
}
