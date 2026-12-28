//! Ogg Opus (RFC 6716, RFC 7845) as messengers send voice in it: one
//! channel, about 24 kbit/s, so that a minute is some 180 KB. A file another
//! program wrote is read too, of one channel or two.

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;

use opus_pure::{
    Application, MAX_PACKET_BYTES, MAX_PACKET_SAMPLES, OggOpusReader, OggOpusWriter, OggPacket,
    OpusDecoder, OpusEncoder, OpusHead, Trim, packet,
};

use crate::RATE;

/// How much of a second its sound takes, in bits.
const BITS: i32 = 24_000;
/// The samples of a packet: 20 ms.
const FRAME: usize = RATE as usize / 50;
/// The samples decoded before a moment moved to, for the decoder to be as it
/// would have been there: 80 ms, as RFC 7845 asks.
const BEFORE: u64 = RATE as u64 * 80 / 1000;
/// The most bytes a page of Ogg has: its last is within so many of the end.
const PAGE: u64 = 65_307;
/// How a page begins, where in it the samples up to its end are told, and
/// where the first page says that what is in it is Opus.
const PAGE_MARK: &[u8] = b"OggS";
const GRANULE_AT: usize = 6;
const OPUS_MARK: &[u8] = b"OpusHead";
const OPUS_AT: usize = 28;

/// A voice being written, as it is heard: 16-bit samples of one channel at
/// [`RATE`].
pub struct OpusWriter<W: Write> {
    encoder: OpusEncoder,
    pages: OggOpusWriter<W>,
    /// What was heard since the last whole packet.
    rest: Vec<i16>,
    /// The samples heard, and those the decoder is to pass over before them.
    heard: u64,
    skipped: u64,
}

impl<W: Write> OpusWriter<W> {
    /// One into `sink`, its head written.
    ///
    /// # Errors
    ///
    /// When `sink` takes nothing.
    pub fn new(sink: W) -> io::Result<Self> {
        let mut encoder =
            OpusEncoder::new(RATE as i32, 1, Application::Voip).map_err(io::Error::other)?;
        encoder.bitrate_bps = BITS;
        let head = OpusHead::for_encoder(&encoder, RATE);
        let skipped = u64::from(head.pre_skip);
        let pages = OggOpusWriter::new(sink, head).map_err(io::Error::other)?;
        Ok(Self { encoder, pages, rest: Vec::with_capacity(FRAME), heard: 0, skipped })
    }

    /// `samples` more were heard.
    ///
    /// # Errors
    ///
    /// When they cannot be written.
    pub fn push(&mut self, samples: &[i16]) -> io::Result<()> {
        self.heard += samples.len() as u64;
        self.rest.extend_from_slice(samples);
        let whole = self.rest.len() / FRAME * FRAME;
        let rest = self.rest.split_off(whole);
        let frames = std::mem::replace(&mut self.rest, rest);
        let mut frames = frames.as_chunks::<FRAME>().0.iter();
        frames.try_for_each(|frame| self.write(frame, FRAME as u64))
    }

    /// The voice ended: the file is whole, as long as what was heard to the
    /// sample.
    ///
    /// # Errors
    ///
    /// When its end cannot be written.
    pub fn finish(mut self) -> io::Result<W> {
        let end = self.skipped + self.heard;
        loop {
            let left = end.saturating_sub(self.pages.granule().cast_unsigned());
            if left == 0 {
                return self.pages.finish().map_err(io::Error::other);
            }
            let mut frame = std::mem::take(&mut self.rest);
            frame.resize(FRAME, 0);
            self.write(&frame, left.min(FRAME as u64))?;
        }
    }

    /// A packet of `frame`, of which `counted` samples are the voice's.
    fn write(&mut self, frame: &[i16], counted: u64) -> io::Result<()> {
        let mut bytes = [0; MAX_PACKET_BYTES];
        let length = self.encoder.encode_s16(frame, FRAME, &mut bytes).map_err(io::Error::other)?;
        self.pages
            .write_packet_with_duration(&bytes[..length], counted as u32)
            .map_err(io::Error::other)
    }
}

/// An Ogg Opus file read from its start, or from a moment of it: an
/// iterator of its pieces, each some stereo frames at [`RATE`], one channel
/// on both sides.
pub struct OpusReader {
    pages: OggOpusReader<BufReader<File>>,
    decoder: OpusDecoder,
    trim: Trim,
    channels: usize,
    frames: u64,
    /// What is left of the piece a moment moved to is in.
    rest: Vec<[f32; 2]>,
    block: Vec<f32>,
}

impl OpusReader {
    /// The one at `path`; none when that is a file of another kind.
    ///
    /// # Errors
    ///
    /// When it cannot be read, or has more than two channels.
    pub fn open(path: &Path) -> io::Result<Option<Self>> {
        let mut file = File::open(path)?;
        let mut head = Vec::new();
        (&file).take((OPUS_AT + OPUS_MARK.len()) as u64).read_to_end(&mut head)?;
        if !head.starts_with(PAGE_MARK) || head.get(OPUS_AT..) != Some(OPUS_MARK) {
            return Ok(None);
        }
        let last = last_granule(&mut file)?;
        file.rewind()?;
        let pages = OggOpusReader::new(BufReader::new(file)).map_err(io::Error::other)?;
        let head = pages.head();
        let channels = usize::from(head.channel_count);
        let decoder = head.decoder(RATE as i32).map_err(io::Error::other)?;
        let trim = Trim::new(head, RATE as i32, channels).map_err(io::Error::other)?;
        let frames = last.saturating_sub(u64::from(head.pre_skip));
        let block = vec![0.0; MAX_PACKET_SAMPLES * channels];
        Ok(Some(Self { pages, decoder, trim, channels, frames, rest: Vec::new(), block }))
    }

    /// How many frames it has, as its last page tells.
    #[must_use]
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// Moved to the frame `to`, the next piece from there. Its pages are
    /// read up to it, as Ogg has no list of them.
    ///
    /// # Errors
    ///
    /// When the file cannot be read from its start again.
    pub fn seek(&mut self, to: u64) -> io::Result<()> {
        self.pages.rewind().map_err(io::Error::other)?;
        self.decoder.reset_state().map_err(io::Error::other)?;
        self.trim =
            Trim::new(self.pages.head(), RATE as i32, self.channels).map_err(io::Error::other)?;
        self.rest.clear();
        while let Some(packet) = self.packet() {
            let samples = packet::samples_48k(&packet.data).unwrap_or(0);
            if self.trim.samples_emitted() + samples as u64 + BEFORE <= to {
                self.trim.keep_range(&packet, samples * self.channels);
                continue;
            }
            let before = self.trim.samples_emitted();
            let piece = self.decode(&packet);
            if self.trim.samples_emitted() > to {
                let past = to.saturating_sub(before) as usize;
                self.rest = piece.get(past..).unwrap_or_default().to_vec();
                break;
            }
        }
        Ok(())
    }

    /// The next packet; none at its end, nor where the file is broken off.
    fn packet(&mut self) -> Option<OggPacket> {
        self.pages.read_packet().ok().flatten()
    }

    /// The frames of `packet` that are to be heard; none of one that does
    /// not decode.
    fn decode(&mut self, packet: &OggPacket) -> Vec<[f32; 2]> {
        let decoded = self.decoder.decode(&packet.data, MAX_PACKET_SAMPLES, &mut self.block);
        let decoded = decoded.unwrap_or(0) * self.channels;
        let heard = self.trim.keep(packet, &self.block[..decoded]);
        let stereo = |frame: &[f32]| [frame[0], *frame.last().unwrap_or(&frame[0])];
        heard.chunks_exact(self.channels).map(stereo).collect()
    }
}

impl Iterator for OpusReader {
    type Item = Vec<[f32; 2]>;

    fn next(&mut self) -> Option<Self::Item> {
        let mut piece = std::mem::take(&mut self.rest);
        while piece.is_empty() {
            let packet = self.packet()?;
            piece = self.decode(&packet);
        }
        Some(piece)
    }
}

/// How many samples there are up to the end of `file`, as its last page
/// says; 0 when none does.
fn last_granule(file: &mut File) -> io::Result<u64> {
    let length = file.metadata()?.len();
    file.seek(SeekFrom::Start(length.saturating_sub(PAGE)))?;
    let mut end = Vec::new();
    file.read_to_end(&mut end)?;
    let granule = |at: usize| {
        let bytes = end.get(at + GRANULE_AT..at + GRANULE_AT + 8)?;
        u64::try_from(i64::from_le_bytes(bytes.try_into().ok()?)).ok()
    };
    let pages = (0..end.len()).rev().filter(|at| end[*at..].starts_with(PAGE_MARK));
    Ok(pages.into_iter().find_map(granule).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::*;
    use crate::tempo::tests::{hum, pitch};

    /// A file of a hum of `samples` at 220 Hz.
    fn written(name: &str, samples: usize) -> PathBuf {
        let path = std::env::temp_dir().join(format!("bek-{name}-{}.ogg", std::process::id()));
        let mut writer = OpusWriter::new(File::create(&path).unwrap()).unwrap();
        // As a microphone gives it, a piece at a time and none of them whole.
        for piece in hum(220.0, samples).chunks(700) {
            writer.push(piece).unwrap();
        }
        writer.finish().unwrap();
        path
    }

    fn heard(reader: &mut OpusReader) -> Vec<i16> {
        let frames = reader.flatten();
        frames.map(|frame| (frame[0] * f32::from(i16::MAX)) as i16).collect()
    }

    #[test]
    fn what_was_heard_is_read_back_as_long_and_as_high() {
        let samples = RATE as usize * 3 + 123;
        let path = written("voice", samples);
        let bytes = fs::metadata(&path).unwrap().len();
        assert!((4_000..14_000).contains(&bytes), "about 24 kbit/s: {bytes} bytes");
        let mut reader = OpusReader::open(&path).unwrap().expect("it is Opus");
        assert_eq!(reader.frames(), samples as u64);
        let heard = heard(&mut reader);
        assert_eq!(heard.len(), samples);
        assert!((pitch(&heard) - 220.0).abs() < 3.0, "{} Hz", pitch(&heard));
        assert!(reader.next().is_none(), "it ended");
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn it_moves_to_a_moment_and_back() {
        let path = written("moved", RATE as usize);
        let mut reader = OpusReader::open(&path).unwrap().expect("it is Opus");
        let whole = heard(&mut reader);
        for to in [30_001, 100, 0] {
            reader.seek(to).unwrap();
            let rest = heard(&mut reader);
            assert_eq!(rest.len(), whole.len() - to as usize);
            let apart = rest
                .iter()
                .zip(&whole[to as usize..])
                .map(|(one, other)| i32::from(*one).abs_diff(i32::from(*other)));
            assert!(apart.max().unwrap_or(0) < 1_200, "the same sound from {to}");
        }
        reader.seek(RATE.into()).unwrap();
        assert!(reader.next().is_none(), "nothing is after its end");
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_file_of_another_kind_is_none_and_one_broken_off_ends_there() {
        let path = written("broken", RATE as usize * 2);
        let bytes = fs::read(&path).unwrap();
        fs::write(&path, &bytes[..bytes.len() / 2]).unwrap();
        let mut reader = OpusReader::open(&path).unwrap().expect("it is Opus");
        assert!(heard(&mut reader).len() < RATE as usize * 2);
        fs::write(&path, b"OggS, but of something else than Opus, however long").unwrap();
        assert!(OpusReader::open(&path).unwrap().is_none());
        fs::write(&path, b"RIFF").unwrap();
        assert!(OpusReader::open(&path).unwrap().is_none());
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_voice_of_nothing_is_a_whole_file_all_the_same() {
        let path = written("nothing", 0);
        let mut reader = OpusReader::open(&path).unwrap().expect("it is Opus");
        assert_eq!((reader.frames(), reader.next()), (0, None));
        fs::remove_file(path).unwrap();
    }
}
