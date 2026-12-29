//! Pictures made of frames, a GIF or a WebP, each read a frame at a time;
//! one that does not move is a reel of one frame.

use std::io::Cursor;
use std::ops::Range;
use std::sync::Arc;

use gif::{ColorOutput, DecodeOptions, DisposalMethod};
use image_webp::WebPDecoder;

/// How long a frame that says it is too short is shown, as browsers do.
const SHORTEST: u32 = 20;
const USUAL: u32 = 100;

/// A picture of frames, at one of them.
pub struct Reel {
    /// The frame's pixels, red, green, blue and opacity.
    pub pixels: Vec<u8>,
    reader: Reader,
}

enum Reader {
    Gif(Box<Gif>),
    WebP { decoder: Box<WebPDecoder<Cursor<Vec<u8>>>>, clear: bool, still: bool },
}

impl Reel {
    /// The one `bytes` are, before its first frame ([`Reel::next`]).
    pub fn read(bytes: Vec<u8>) -> Option<Self> {
        if bytes.starts_with(b"GIF8") {
            let gif = Gif::new(bytes)?;
            let (width, height) = (gif.decoder.width().into(), gif.decoder.height().into());
            return Some(Self::of(width, height, Reader::Gif(Box::new(gif))));
        }
        let mut decoder = Box::new(WebPDecoder::new(Cursor::new(bytes)).ok()?);
        let ((width, height), clear) = (decoder.dimensions(), decoder.has_alpha());
        let still = !decoder.is_animated();
        if !still {
            // What shows through it is the page.
            decoder.set_background_color([0; 4]).ok()?;
        }
        Some(Self::of(width, height, Reader::WebP { decoder, clear, still }))
    }

    fn of(width: u32, height: u32, reader: Reader) -> Self {
        let pixels = vec![0; width as usize * height as usize * 4];
        Self { pixels, reader }
    }

    /// The next frame drawn: how long it is shown, in ms; none past the
    /// last, or when it cannot be read.
    pub fn next(&mut self) -> Option<u32> {
        let lasts = match &mut self.reader {
            Reader::Gif(gif) => gif.next(&mut self.pixels)?,
            Reader::WebP { decoder, clear, still } => {
                let mut colours = vec![0; decoder.output_buffer_size()?];
                let lasts = if *still {
                    decoder.read_image(&mut colours).ok().map(|()| 0)?
                } else {
                    decoder.read_frame(&mut colours).ok()?
                };
                spread(&colours, *clear, &mut self.pixels);
                lasts
            }
        };
        Some(if lasts < SHORTEST { USUAL } else { lasts })
    }

    /// Before its first frame again; whether it is.
    pub fn rewind(&mut self) -> bool {
        match &mut self.reader {
            Reader::Gif(gif) => {
                self.pixels.fill(0);
                gif.rewind()
            }
            Reader::WebP { decoder, still, .. } => {
                if !*still {
                    decoder.reset_animation();
                }
                true
            }
        }
    }

    /// Whether it is known to have one frame only.
    pub fn is_still(&self) -> bool {
        matches!(self.reader, Reader::WebP { still: true, .. })
    }
}

/// `colours`, of three or, when it is `clear`, four bytes a pixel, as pixels.
fn spread(colours: &[u8], clear: bool, pixels: &mut [u8]) {
    if clear {
        let most = colours.len().min(pixels.len());
        pixels[..most].copy_from_slice(&colours[..most]);
        return;
    }
    for (pixel, from) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(colours.as_chunks::<3>().0) {
        *pixel = [from[0], from[1], from[2], u8::MAX];
    }
}

struct Gif {
    bytes: Arc<[u8]>,
    decoder: Decoder,
    /// What the last frame leaves for the next: whether the part it is of
    /// is cleared, or put back as it was before it.
    after: Option<(Part, Option<Vec<u8>>)>,
}

type Decoder = gif::Decoder<Cursor<Arc<[u8]>>>;

/// Where a frame is on the whole picture.
#[derive(Clone, Copy)]
struct Part {
    left: usize,
    top: usize,
    width: usize,
    height: usize,
}

impl Part {
    /// Its rows, as they are among the pixels of a picture so wide and high.
    fn rows(self, across: usize, down: usize) -> impl Iterator<Item = Range<usize>> {
        let width = self.width.min(across.saturating_sub(self.left));
        (self.top..(self.top + self.height).min(down)).map(move |row| {
            let begins = (row * across + self.left.min(across)) * 4;
            begins..begins + width * 4
        })
    }
}

impl Gif {
    fn new(bytes: Vec<u8>) -> Option<Self> {
        let bytes: Arc<[u8]> = bytes.into();
        let decoder = begin(&bytes)?;
        Some(Self { bytes, decoder, after: None })
    }

    fn rewind(&mut self) -> bool {
        self.after = None;
        begin(&self.bytes).map(|decoder| self.decoder = decoder).is_some()
    }

    fn next(&mut self, pixels: &mut [u8]) -> Option<u32> {
        let (across, down) = (self.decoder.width().into(), self.decoder.height().into());
        let frame = self.decoder.read_next_frame().ok()??;
        if let Some((part, before)) = self.after.take() {
            for row in part.rows(across, down) {
                match &before {
                    Some(before) => pixels[row.clone()].copy_from_slice(&before[row]),
                    None => pixels[row].fill(0),
                }
            }
        }
        let part = Part {
            left: frame.left.into(),
            top: frame.top.into(),
            width: frame.width.into(),
            height: frame.height.into(),
        };
        self.after = match frame.dispose {
            DisposalMethod::Background => Some((part, None)),
            DisposalMethod::Previous => Some((part, Some(pixels.to_vec()))),
            DisposalMethod::Any | DisposalMethod::Keep => None,
        };
        let a_row = part.width.max(1) * 4;
        for (row, from) in part.rows(across, down).zip(frame.buffer.chunks(a_row)) {
            let onto = pixels[row].as_chunks_mut::<4>().0;
            for (pixel, colour) in onto.iter_mut().zip(from.as_chunks::<4>().0) {
                if colour[3] > 0 {
                    *pixel = *colour;
                }
            }
        }
        Some(u32::from(frame.delay) * 10)
    }
}

fn begin(bytes: &Arc<[u8]>) -> Option<Decoder> {
    let mut options = DecodeOptions::new();
    options.set_color_output(ColorOutput::RGBA);
    options.read_info(Cursor::new(Arc::clone(bytes))).ok()
}

#[cfg(test)]
pub mod tests {
    use gif::{Encoder, Frame, Repeat};

    use super::*;

    const RED: [u8; 4] = [255, 0, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];
    const NOTHING: [u8; 4] = [0; 4];

    /// Two by one: red, then blue on the right half, for its time only or
    /// not, `more` times.
    pub fn frames(dispose: DisposalMethod, more: usize) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = Encoder::new(&mut out, 2, 1, &[255, 0, 0, 0, 0, 255]).unwrap();
        encoder.set_repeat(Repeat::Infinite).unwrap();
        let first = Frame { width: 2, height: 1, buffer: vec![0, 0].into(), ..Frame::default() };
        encoder.write_frame(&Frame { delay: 10, ..first }).unwrap();
        let second = Frame { left: 1, width: 1, height: 1, dispose, ..Frame::default() };
        for _ in 0..more {
            let blue = Frame { buffer: vec![1].into(), delay: 0, ..second.clone() };
            encoder.write_frame(&blue).unwrap();
        }
        drop(encoder);
        out
    }

    #[test]
    fn a_gif_is_drawn_frame_by_frame_over_what_was_there() {
        let mut reel = Reel::read(frames(DisposalMethod::Keep, 1)).unwrap();
        for _ in 0..2 {
            assert_eq!((reel.next(), &reel.pixels), (Some(100), &[RED, RED].concat()));
            assert_eq!((reel.next(), &reel.pixels), (Some(USUAL), &[RED, BLUE].concat()));
            assert_eq!(reel.next(), None, "it is over");
            assert!(reel.rewind());
        }
    }

    #[test]
    fn what_a_frame_leaves_for_the_next_is_as_it_says() {
        for (dispose, left) in [(DisposalMethod::Background, NOTHING), (DisposalMethod::Keep, BLUE)]
        {
            let mut reel = Reel::read(frames(dispose, 1)).unwrap();
            let Reader::Gif(gif) = &mut reel.reader else { panic!("a GIF") };
            while gif.next(&mut reel.pixels).is_some() {}
            let after = gif.after.take().map(|(part, _)| part.rows(2, 1).next().unwrap());
            if let Some(row) = after {
                reel.pixels[row].fill(0);
            }
            assert_eq!(reel.pixels, [RED, left].concat());
        }
    }

    #[test]
    fn a_webp_that_does_not_move_is_one_frame() {
        let mut bytes = Vec::new();
        let encoder = image_webp::WebPEncoder::new(&mut bytes);
        encoder.encode(&RED, 1, 1, image_webp::ColorType::Rgba8).unwrap();
        let mut reel = Reel::read(bytes).unwrap();
        assert!(reel.is_still() && reel.next().is_some());
        assert_eq!(reel.pixels, RED);
    }

    #[test]
    fn what_is_no_such_picture_is_not_read() {
        assert!(Reel::read(b"GIF89a".to_vec()).is_none());
        assert!(Reel::read(b"neither".to_vec()).is_none());
    }
}
