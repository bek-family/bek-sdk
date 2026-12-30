//! The phone's camera, stood in for by a picture the preview is given
//! (`--camera`, a test's `camera`): the app sees it as it would what is
//! before the phone, on the back and on the front, near and wide alike, in
//! a call too; a photo is that picture among the shared files, a video its
//! name alone; and a code in it is read as the phone reads one. Its phone
//! has every camera there is, or those a test gives it.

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

/// What the phone's cameras are, and what they say, as a test's `[cameras]`
/// gives them: what it leaves out, the phone has not, or does not say.
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhoneCameras {
    /// Those beside the one on its back, and what they can do.
    #[serde(default)]
    has: Vec<Ability>,
    /// The pixels of a photo of all the sensor sees, across and down; the
    /// picture's when it says none.
    photo: Option<(u32, u32)>,
    /// A video's pixels, and its frames a second.
    video: Option<(u32, u32)>,
    rate: Option<u32>,
}

/// Something a phone's cameras may have, or do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Ability {
    Front,
    Wide,
    Light,
    Steady,
    AllPixels,
    FourK,
    Place,
}

impl PhoneCameras {
    /// A phone that has them all, its videos as phones record them.
    #[must_use]
    pub fn all() -> Self {
        use Ability::{AllPixels, FourK, Front, Light, Place, Steady, Wide};
        let has = vec![Front, Wide, Light, Steady, AllPixels, FourK, Place];
        Self { has, photo: None, video: Some((1080, 1920)), rate: Some(30) }
    }

    fn cameras(&self) -> Cameras {
        let has = |ability| self.has.contains(&ability);
        Cameras {
            back: true,
            front: has(Ability::Front),
            wide: has(Ability::Wide),
            light: has(Ability::Light),
            steady: has(Ability::Steady),
            all_pixels: has(Ability::AllPixels),
            four_k: has(Ability::FourK),
            place: has(Ability::Place),
        }
    }

    /// The pixels of a photo of `sight`, of a picture of `size`: every one
    /// of the sensor's is twice as many each way.
    fn photo_of(&self, sight: Sight, size: (u32, u32)) -> (u32, u32) {
        let (across, down) = cut(self.photo.unwrap_or(size), sight.shape);
        let each = if sight.all_pixels { 2 } else { 1 };
        (each * across, each * down)
    }

    /// The pixels of a video of `sight`: in 4K twice as many each way.
    fn video_of(&self, sight: Sight) -> Option<(u32, u32)> {
        let each = if sight.four_k { 2 } else { 1 };
        self.video.map(|(across, down)| (each * across, each * down))
    }
}

/// The most of a picture of `size` in `shape`, across and down.
fn cut((width, height): (u32, u32), (across, down): (u32, u32)) -> (u32, u32) {
    if width * down > height * across {
        (height * across / down, height)
    } else {
        (width, width * down / across)
    }
}

/// The camera: its picture and the file that is, what its phone has, what
/// the app was shown of it, and how many photos and videos were taken.
pub struct Camera {
    file: PathBuf,
    phone: PhoneCameras,
    picture: RgbaImage,
    shown: Option<Sight>,
    looked: bool,
    taken: u32,
}

impl Camera {
    /// One that sees the picture in `file`, of a phone with these cameras.
    ///
    /// # Errors
    ///
    /// When that is no picture.
    pub fn of(file: &Path, phone: PhoneCameras) -> Result<Self, String> {
        let picture =
            image::open(file).map_err(|error| format!("{}: {error}", file.display()))?.into_rgba8();
        Ok(Self { file: file.to_owned(), phone, picture, shown: None, looked: false, taken: 0 })
    }

    /// The file its picture is.
    #[must_use]
    pub fn file(&self) -> &Path {
        &self.file
    }

    /// The cameras its phone has.
    #[must_use]
    pub fn cameras(&self) -> Cameras {
        self.phone.cameras()
    }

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
            app.set_photo_size(self.phone.photo_of(sight, (width, height)));
            app.set_video_size(self.phone.video_of(sight));
            app.set_video_rate(self.phone.rate);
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
            CameraAsk::StopVideo => format!("VID_{FIRST}_{moment}.mp4"),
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

    #[test]
    fn a_photo_of_every_pixel_is_twice_as_large_each_way() {
        let phone = PhoneCameras { photo: Some((3000, 4000)), ..PhoneCameras::all() };
        let sight = Sight { all_pixels: true, ..Sight::default() };
        assert_eq!(phone.photo_of(sight, (804, 1600)), (6000, 8000));
        assert_eq!(PhoneCameras::all().photo_of(Sight::default(), (1200, 1600)), (1200, 1600));
    }

    #[test]
    fn a_video_in_four_k_is_twice_as_large_each_way() {
        let (phone, plain) = (PhoneCameras::all(), Sight::default());
        assert_eq!(phone.video_of(plain), Some((1080, 1920)));
        assert_eq!(phone.video_of(Sight { four_k: true, ..plain }), Some((2160, 3840)));
    }

    #[test]
    fn a_phone_has_what_a_test_gives_it_and_nothing_else() {
        let phone: PhoneCameras =
            toml::from_str("has = [\"front\", \"all-pixels\"]\nrate = 24").unwrap();
        let cameras = phone.cameras();
        assert!(cameras.back && cameras.front && cameras.all_pixels);
        assert!(!cameras.wide && !cameras.light && !cameras.steady);
        assert_eq!((phone.video, phone.rate), (None, Some(24)));
        assert!(toml::from_str::<PhoneCameras>("has = [\"back door\"]").is_err());
    }
}
