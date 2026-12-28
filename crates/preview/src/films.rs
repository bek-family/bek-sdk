//! Videos opened for the preview, for their first frame and their length:
//! the camera's own as the phone does, any other (MP4, `QuickTime`, Matroska)
//! by the computer's `ffmpeg`, where there is one.

use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;

use apphost::{Film, open_film};

/// The video in `file`, whichever kind it is; none for one the preview
/// cannot open.
pub fn film(file: &Path) -> Option<Film> {
    open_film(file, Some(&(Arc::new(open) as apphost::OpenFilm)))
}

/// The video in `file`, opened by `ffmpeg`.
pub fn open(file: &Path) -> Option<Film> {
    let first = ["-frames:v", "1", "-f", "image2pipe", "-c:v", "png", "pipe:1"];
    let png = said("ffmpeg", &["-i"], file, &first)?;
    let frame = image::load_from_memory(&png).ok()?.into_rgba8();
    let length = ["-show_entries", "format=duration", "-of", "csv=p=0"];
    let seconds = said("ffprobe", &length, file, &[])
        .and_then(|seconds| String::from_utf8(seconds).ok()?.trim().parse::<f64>().ok());
    let length_ms = (seconds.unwrap_or(0.0) * 1000.0) as u32;
    let (width, height) = frame.dimensions();
    Some(Film { width, height, rgba: frame.into_raw(), length_ms })
}

/// What `program` says of `file`, named between what is `before` it and
/// `after`; none when it is not there, or fails.
fn said(program: &str, before: &[&str], file: &Path, after: &[&str]) -> Option<Vec<u8>> {
    // A name that begins as an address is a file's all the same.
    let mut named = OsString::from("file:");
    named.push(file);
    let mut command = Command::new(program);
    command.args(["-v", "error"]).args(before).arg(named).args(after);
    let out = command.stdin(Stdio::null()).output().ok()?;
    out.status.success().then_some(out.stdout)
}
