//! The phone's camera, stood in for by a picture the preview is given
//! (`--camera`, a test's `camera`): the app sees it as it would what is
//! before the phone, on the back and on the front, near and wide alike, in
//! a call too; a
//! photo is that picture among the shared files, a video its name alone;
//! and a code in it is read as the phone reads one.

use std::fs;
use std::path::{Path, PathBuf};

use apphost::{App, CameraAsk, Cameras, Sight};
use image::RgbaImage;

/// The names of the photos and videos taken: as the phone names them, at
/// its test moment, a second apart.
const FIRST: u32 = 20_261_110;
const NOON: u32 = 120_000;

/// How loud it is before the phone, always.
const LOUDNESS: u32 = 40;

/// The most of a picture of `size` in `shape`, across and down.
fn cut((width, height): (u32, u32), (across, down): (u32, u32)) -> (u32, u32) {
    if width * down > height * across {
        (height * across / down, height)
    } else {
        (width, width * down / across)
    }
}

/// The camera: its picture and the file that is, what the app was shown of
/// it, and how many photos and videos were taken.
pub struct Camera {
    file: PathBuf,
    picture: RgbaImage,
    shown: Option<Sight>,
    looked: bool,
    taken: u32,
}

impl Camera {
    /// One that sees the picture in `file`.
    ///
    /// # Errors
    ///
    /// When that is no picture.
    pub fn of(file: &Path) -> Result<Self, String> {
        let picture =
            image::open(file).map_err(|error| format!("{}: {error}", file.display()))?.into_rgba8();
        Ok(Self { file: file.to_owned(), picture, shown: None, looked: false, taken: 0 })
    }

    /// The file its picture is.
    #[must_use]
    pub fn file(&self) -> &Path {
        &self.file
    }

    /// The cameras of a phone that has them all.
    pub const ALL: Cameras = Cameras { back: true, front: true, wide: true, light: true };

    /// An app begun: it has seen nothing yet.
    pub fn begin(&mut self) {
        (self.shown, self.looked) = (None, false);
    }

    /// The app shown what the camera sees, once it asks, and what it asked
    /// done, a line for each; `shared` is the shared files' folder.
    pub fn answer(&mut self, app: &mut App, shared: Option<&Path>) -> Vec<String> {
        let (width, height) = self.picture.dimensions();
        let sight = app.camera_view();
        if sight != self.shown {
            self.shown = sight
                .filter(|_| app.put_camera_frame(width, height, self.picture.as_raw().clone()));
            if self.shown.is_some() {
                app.set_loudness(Some(LOUDNESS));
                app.refresh();
            }
        }
        if let Some(sight) = app.camera_view() {
            app.set_photo_size(cut((width, height), sight.shape));
        }
        let reads = app.reads_codes();
        if reads && !self.looked {
            app.give_code(apphost::code_in(width, height, self.picture.as_raw()));
        }
        self.looked = reads;
        let asks = app.take_camera_asks();
        for ask in &asks {
            self.take(app, *ask, shared);
        }
        asks.iter().map(|ask| format!("camera: {ask:?}")).collect()
    }

    fn take(&mut self, app: &mut App, ask: CameraAsk, shared: Option<&Path>) {
        let moment = NOON + self.taken;
        let name = match ask {
            CameraAsk::Take => format!("IMG_{FIRST}_{moment}.jpg"),
            CameraAsk::StopVideo => format!("VID_{FIRST}_{moment}.avi"),
            _ => return,
        };
        self.taken += 1;
        if let (CameraAsk::Take, Some(shared)) = (ask, shared) {
            // What it cannot keep, a gallery does not show.
            let _ = fs::copy(&self.file, shared.join("Pictures").join(&name));
        }
        app.set_camera_last(name);
        app.refresh();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_photo_is_the_most_of_the_picture_in_its_shape() {
        assert_eq!(cut((1200, 1600), (3, 4)), (1200, 1600));
        assert_eq!(cut((1200, 1600), (1, 1)), (1200, 1200));
        assert_eq!(cut((1200, 1600), (1, 2)), (800, 1600));
    }
}
