//! The phone's camera, for an app whose manifest needs `camera`. The
//! embedder says which cameras the phone has, and gives the app what the
//! one it uses sees, frame by frame, once the app asked for its view: the
//! view is a picture of the app's, put in place as each frame comes. A
//! photo, a video, or the other camera, the app asks for; the embedder
//! takes the photo into the shared Pictures folder, or records the video
//! into Movies, and says its name.

use render::Bitmap;

use crate::bindings::bek::phone::camera;
use crate::state::AppState;

/// The phone's cameras: whether it has one on its back, and on its front;
/// beside the one on its back, a wide one and a light; and whether it can
/// hold a video steady, take every pixel of the sensor on its back, four for
/// each of a photo's else, and record videos with that one twice as large
/// each way (4K); and whether the phone finds where it is, for them to say.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "each is there or not")]
pub struct Cameras {
    pub back: bool,
    pub front: bool,
    pub wide: bool,
    pub light: bool,
    pub steady: bool,
    pub all_pixels: bool,
    pub four_k: bool,
    pub place: bool,
}

/// What an app sees through its camera: the one on the front or the one on
/// the back, how near, in tenths, how much lighter, in tenths of a stop,
/// where it is to be sharp, the shape of it, across and down, and whether
/// its light is lit; and what it is for: a video, or else a photo; videos
/// held steady; and photos of every pixel, and videos in 4K, each of which
/// only the plain camera on the back takes, as it is, on its own side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "each is so or not, whatever the others are")]
pub struct Sight {
    pub front: bool,
    pub zoom: u32,
    pub exposure: i32,
    pub focus: Option<Spot>,
    pub shape: (u32, u32),
    pub light: bool,
    pub video: bool,
    pub steady: bool,
    pub all_pixels: bool,
    pub four_k: bool,
}

/// A place in the view, in thousandths across and down it, and which of
/// those asked for it is: the same place asked for again is another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    pub across: u32,
    pub down: u32,
    pub nth: u32,
}

/// As a camera sees, in tenths; what the wide one's is; twice as near; and
/// the nearest.
pub const PLAIN: u32 = 10;
pub const WIDE: u32 = 6;
const NEAR: u32 = 20;
const NEAREST: u32 = 80;
/// The shape of a sensor's picture; and the most a view is made lighter.
const WHOLE: (u32, u32) = (3, 4);
const LIGHTEST: i32 = 20;

/// What an app asked of the camera.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraAsk {
    /// A photo of what the camera sees.
    Take,
    /// The camera on the front, or the one on the back.
    UseFront(bool),
    /// A video begun, and ended.
    StartVideo,
    StopVideo,
    /// The video paused, and on again.
    PauseVideo,
    ResumeVideo,
}

/// The camera as an app has it: the phone's cameras, its view's picture
/// once it asked for it, what it sees through it, its last photo's or
/// video's name, and whether it records.
#[derive(Debug, Default)]
#[allow(clippy::struct_excessive_bools, reason = "each is so or not, whatever the others are")]
pub struct CameraState {
    pub cameras: Cameras,
    pub view: Option<u32>,
    pub sight: Sight,
    pub last: Option<String>,
    pub recording: bool,
    /// Whether the video is paused; whether the codes in the view are read,
    /// and what the one in it says.
    pub paused: bool,
    pub codes: bool,
    pub code: Option<String>,
    /// A photo's pixels as it would be taken, across and down; and how loud
    /// what the video hears is, from 0 to 100.
    pub photo: Option<(u32, u32)>,
    pub loudness: Option<u32>,
    /// A video's pixels as it would be recorded, across and down, and its
    /// frames a second.
    pub video: Option<(u32, u32)>,
    pub rate: Option<u32>,
    /// Whether photos and videos say where they were taken.
    pub places: bool,
}

/// The most asks an app may leave untaken.
const MAX_ASKS: usize = 8;
/// The view's picture before its first frame: black, as wide as a frame is
/// to its height.
const FIRST: (u32, u32) = (16, 9);

impl camera::Host for AppState {
    fn view(&mut self) -> wasmtime::Result<Option<u32>> {
        if !self.may("camera") || !self.camera.cameras.back {
            return Ok(None);
        }
        if self.camera.view.is_none() {
            let (width, height) = FIRST;
            let black = [0, 0, 0, 255].repeat((width * height) as usize);
            self.camera.view =
                Bitmap::from_rgba(width, height, black).map(|first| self.images.insert(first));
        }
        Ok(self.camera.view)
    }

    fn take(&mut self) -> wasmtime::Result<()> {
        self.ask_camera(CameraAsk::Take);
        Ok(())
    }

    fn last(&mut self) -> wasmtime::Result<Option<String>> {
        Ok(self.camera.last.clone())
    }

    fn start_video(&mut self) -> wasmtime::Result<()> {
        let films = self.films.going.is_some();
        if !self.camera.recording && !films && self.camera.view.is_some() {
            (self.camera.recording, self.camera.paused) = (true, false);
            self.camera.sight.all_pixels = false;
            self.ask_camera(CameraAsk::StartVideo);
        }
        Ok(())
    }

    fn stop_video(&mut self) -> wasmtime::Result<()> {
        if self.camera.recording {
            self.camera.recording = false;
            self.ask_camera(CameraAsk::StopVideo);
        }
        Ok(())
    }

    fn pause_video(&mut self) -> wasmtime::Result<()> {
        if self.camera.recording && !self.camera.paused {
            self.camera.paused = true;
            self.ask_camera(CameraAsk::PauseVideo);
        }
        Ok(())
    }

    fn resume_video(&mut self) -> wasmtime::Result<()> {
        if self.camera.recording && self.camera.paused {
            self.camera.paused = false;
            self.ask_camera(CameraAsk::ResumeVideo);
        }
        Ok(())
    }

    fn video_paused(&mut self) -> wasmtime::Result<bool> {
        Ok(self.camera.recording && self.camera.paused)
    }

    fn start_film(&mut self, path: String, side: u32) -> wasmtime::Result<bool> {
        Ok(self.begin_film(&path, side))
    }

    fn film(&mut self) -> wasmtime::Result<Option<camera::Filming>> {
        Ok(self.film_now())
    }

    fn stop_film(&mut self) -> wasmtime::Result<()> {
        self.end_film(true);
        Ok(())
    }

    fn drop_film(&mut self) -> wasmtime::Result<()> {
        self.end_film(false);
        Ok(())
    }

    fn film_ended(&mut self) -> wasmtime::Result<Option<u32>> {
        Ok(self.films.ended.take())
    }

    fn photo_size(&mut self) -> wasmtime::Result<Option<(u32, u32)>> {
        Ok(self.camera.photo.filter(|_| self.may("camera")))
    }

    /// As the phone says; else as large as its view, a video being what is
    /// shown, frame by frame.
    fn video_size(&mut self) -> wasmtime::Result<Option<(u32, u32)>> {
        if let Some(size) = self.camera.video.filter(|_| self.may("camera")) {
            return Ok(Some(size));
        }
        let shown = self.camera.photo.and(self.camera.view);
        let view = shown.and_then(|view| self.images.get(view));
        Ok(view.map(|view| (view.width(), view.height())))
    }

    fn video_rate(&mut self) -> wasmtime::Result<Option<u32>> {
        Ok(self.camera.rate.filter(|_| self.may("camera")))
    }

    fn for_video(&mut self, on: bool) -> wasmtime::Result<()> {
        if self.may_choose() {
            self.camera.sight.video = on;
            self.camera.sight.all_pixels &= !on;
            self.camera.sight.four_k &= on;
        }
        Ok(())
    }

    fn can_steady(&mut self) -> wasmtime::Result<bool> {
        Ok(self.may("camera") && self.camera.cameras.steady)
    }

    fn steady(&mut self, on: bool) -> wasmtime::Result<()> {
        if self.may_choose() {
            self.camera.sight.steady = on && self.camera.cameras.steady;
        }
        Ok(())
    }

    fn can_all_pixels(&mut self) -> wasmtime::Result<bool> {
        Ok(self.may("camera") && self.camera.cameras.all_pixels)
    }

    fn all_pixels(&mut self, on: bool) -> wasmtime::Result<()> {
        if self.may_choose() {
            self.camera.sight.all_pixels = on && self.camera.takes_all_pixels();
        }
        Ok(())
    }

    fn can_four_k(&mut self) -> wasmtime::Result<bool> {
        Ok(self.may("camera") && self.camera.cameras.four_k)
    }

    fn four_k(&mut self, on: bool) -> wasmtime::Result<()> {
        if self.may_choose() {
            self.camera.sight.four_k = on && self.camera.records_four_k();
        }
        Ok(())
    }

    fn can_place(&mut self) -> wasmtime::Result<bool> {
        Ok(self.may("camera") && self.may("location") && self.camera.cameras.place)
    }

    fn place(&mut self, on: bool) -> wasmtime::Result<()> {
        self.camera.places = on && self.can_place()?;
        self.requests.place |= self.camera.places;
        Ok(())
    }

    fn loudness(&mut self) -> wasmtime::Result<Option<u32>> {
        Ok(self.camera.loudness.filter(|_| self.camera.recording))
    }

    fn read_codes(&mut self, on: bool) -> wasmtime::Result<()> {
        self.camera.codes = on && self.may("camera");
        self.camera.code = None;
        Ok(())
    }

    fn code(&mut self) -> wasmtime::Result<Option<String>> {
        Ok(self.camera.code.clone())
    }

    fn recording(&mut self) -> wasmtime::Result<bool> {
        Ok(self.camera.recording)
    }

    fn has_front(&mut self) -> wasmtime::Result<bool> {
        Ok(self.may("camera") && self.camera.cameras.front)
    }

    fn use_front(&mut self, front: bool) -> wasmtime::Result<()> {
        let other = front != self.camera.sight.front;
        if self.may("camera") && (!front || self.camera.cameras.front) && other {
            let Sight { exposure, shape, video, steady, .. } = self.camera.sight;
            self.camera.sight = Sight { front, exposure, shape, video, steady, ..Sight::default() };
            self.ask_camera(CameraAsk::UseFront(front));
        }
        Ok(())
    }

    fn zooms(&mut self) -> wasmtime::Result<Vec<u32>> {
        let none = vec![PLAIN];
        Ok(if self.may("camera") { self.camera.zooms() } else { none })
    }

    fn nearest(&mut self) -> wasmtime::Result<u32> {
        Ok(if self.may("camera") { self.camera.nearest() } else { PLAIN })
    }

    fn zoom(&mut self, tenths: u32) -> wasmtime::Result<()> {
        let widest = self.camera.zooms().first().copied().unwrap_or(PLAIN);
        let sees = (widest..=self.camera.nearest()).contains(&tenths);
        if self.may("camera") && !self.camera.recording && sees {
            self.camera.sight.zoom = tenths;
            self.camera.sight.all_pixels &= tenths == PLAIN;
            self.camera.sight.four_k &= tenths == PLAIN;
        }
        Ok(())
    }

    fn focus(&mut self, across: u32, down: u32) -> wasmtime::Result<()> {
        if self.may("camera") {
            let nth = self.camera.sight.focus.map_or(0, |spot| spot.nth.wrapping_add(1));
            let (across, down) = (across.min(1000), down.min(1000));
            self.camera.sight.focus = Some(Spot { across, down, nth });
        }
        Ok(())
    }

    fn exposure(&mut self, tenths: i32) -> wasmtime::Result<()> {
        if self.may("camera") {
            self.camera.sight.exposure = tenths.clamp(-LIGHTEST, LIGHTEST);
        }
        Ok(())
    }

    fn shape(&mut self, across: u32, down: u32) -> wasmtime::Result<()> {
        let upright = (1..=100).contains(&across) && (across..=100).contains(&down);
        if self.may("camera") && !self.camera.recording && upright {
            self.camera.sight.shape = (across, down);
        }
        Ok(())
    }

    fn has_light(&mut self) -> wasmtime::Result<bool> {
        Ok(self.may("camera") && self.camera.has_light())
    }

    fn light(&mut self, on: bool) -> wasmtime::Result<()> {
        self.camera.sight.light = on && self.may("camera") && self.camera.has_light();
        Ok(())
    }
}

impl Default for Sight {
    /// The camera on the back, as it is, in the light there is, for a photo.
    fn default() -> Self {
        Self {
            front: false,
            zoom: PLAIN,
            exposure: 0,
            focus: None,
            shape: WHOLE,
            light: false,
            video: false,
            steady: false,
            all_pixels: false,
            four_k: false,
        }
    }
}

impl CameraState {
    fn zooms(&self) -> Vec<u32> {
        let wide = (self.cameras.wide && !self.sight.front).then_some(WIDE);
        let near = self.cameras.back.then_some(NEAR);
        wide.into_iter().chain([PLAIN]).chain(near).collect()
    }

    fn nearest(&self) -> u32 {
        if self.cameras.back { NEAREST } else { PLAIN }
    }

    /// The light is beside the one on the back.
    fn has_light(&self) -> bool {
        self.cameras.light && !self.sight.front
    }

    /// Whether a photo now can be of every pixel of the sensor.
    fn takes_all_pixels(&self) -> bool {
        let Sight { front, zoom, video, .. } = self.sight;
        self.cameras.all_pixels && !front && zoom == PLAIN && !video
    }

    /// Whether a video now can be in 4K.
    fn records_four_k(&self) -> bool {
        let Sight { front, zoom, video, .. } = self.sight;
        self.cameras.four_k && !front && zoom == PLAIN && video
    }
}

impl AppState {
    /// Whether the app may choose now what its view is for, and how: not
    /// while a video or a film is recorded, which stays as it was begun.
    fn may_choose(&self) -> bool {
        self.may("camera") && !self.camera.recording && self.films.going.is_none()
    }

    fn ask_camera(&mut self, ask: CameraAsk) {
        if self.may("camera") && self.camera.cameras.back && self.requests.camera.len() < MAX_ASKS {
            self.requests.camera.push(ask);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::camera::Host as _;
    use super::*;
    use crate::calls::tests::state;

    /// An app that needs `camera`, on a phone with all there is.
    fn app() -> AppState {
        let mut app = state(&["camera"]);
        app.camera.cameras = Cameras {
            back: true,
            front: true,
            wide: true,
            light: true,
            steady: true,
            all_pixels: true,
            four_k: true,
            place: true,
        };
        app
    }

    #[test]
    fn the_back_sees_wide_and_near_and_the_front_near() {
        let mut camera = CameraState::default();
        assert_eq!((camera.zooms(), camera.nearest()), (vec![PLAIN], PLAIN));
        camera.cameras =
            Cameras { back: true, front: true, wide: true, light: true, ..Cameras::default() };
        assert_eq!((camera.zooms(), camera.has_light()), (vec![WIDE, PLAIN, NEAR], true));
        camera.sight.front = true;
        assert_eq!((camera.zooms(), camera.has_light()), (vec![PLAIN, NEAR], false));
        camera = CameraState::default();
        camera.cameras.back = true;
        assert_eq!((camera.zooms(), camera.has_light()), (vec![PLAIN, NEAR], false));
    }

    #[test]
    fn what_a_view_is_for_is_kept_as_the_other_camera_is_turned_to_but_not_every_pixel() {
        let mut app = app();
        let first = app.camera.sight;
        assert!(!first.video && !first.steady && !first.all_pixels);
        app.steady(true).unwrap();
        app.all_pixels(true).unwrap();
        assert!(app.camera.sight.all_pixels);
        app.use_front(true).unwrap();
        assert!(app.camera.sight.steady && !app.camera.sight.all_pixels);
        app.for_video(true).unwrap();
        app.use_front(false).unwrap();
        let Sight { video, steady, all_pixels, .. } = app.camera.sight;
        assert_eq!((video, steady, all_pixels), (true, true, false));
    }

    #[test]
    fn every_pixel_is_taken_only_by_the_plain_camera_on_the_back_for_a_photo() {
        let mut app = app();
        let takes = |app: &mut AppState| {
            app.all_pixels(true).unwrap();
            app.camera.sight.all_pixels
        };
        assert!(takes(&mut app));
        app.zoom(WIDE).unwrap();
        assert!(!app.camera.sight.all_pixels, "off by itself as it is zoomed");
        assert!(!takes(&mut app));
        app.zoom(PLAIN).unwrap();
        assert!(!app.camera.sight.all_pixels && takes(&mut app));
        app.for_video(true).unwrap();
        assert!(!app.camera.sight.all_pixels && !takes(&mut app));
        app.for_video(false).unwrap();
        app.use_front(true).unwrap();
        assert!(!takes(&mut app));
    }

    #[test]
    fn a_video_is_in_four_k_only_by_the_plain_camera_on_the_back() {
        let mut app = app();
        let records = |app: &mut AppState| {
            app.four_k(true).unwrap();
            app.camera.sight.four_k
        };
        assert!(!records(&mut app), "its view is for photos");
        app.for_video(true).unwrap();
        assert!(records(&mut app));
        app.zoom(NEAR).unwrap();
        assert!(!app.camera.sight.four_k && !records(&mut app));
        app.zoom(PLAIN).unwrap();
        assert!(records(&mut app));
        app.for_video(false).unwrap();
        assert!(!app.camera.sight.four_k, "nor is a photo");
        app.for_video(true).unwrap();
        assert!(records(&mut app));
        app.use_front(true).unwrap();
        assert!(!app.camera.sight.four_k && !records(&mut app));
        app.use_front(false).unwrap();
        camera::Host::view(&mut app).unwrap();
        assert!(records(&mut app));
        app.start_video().unwrap();
        app.four_k(false).unwrap();
        assert!(app.camera.sight.four_k, "it stays what it was begun as");
    }

    #[test]
    fn photos_say_where_they_were_taken_only_when_told_to_by_an_app_that_may_know_it() {
        let mut app = app();
        app.place(true).unwrap();
        assert!(!app.can_place().unwrap() && !app.camera.places, "it needs no location");
        app.needs.push("location".to_owned());
        assert!(app.can_place().unwrap() && !app.requests.place, "nothing is sought yet");
        app.place(true).unwrap();
        assert!(app.camera.places && app.requests.place);
        app.place(false).unwrap();
        assert!(!app.camera.places);
        app.camera.cameras.place = false;
        app.place(true).unwrap();
        assert!(!app.can_place().unwrap() && !app.camera.places, "a phone that finds none");
    }

    #[test]
    fn a_video_stays_what_it_was_begun_as() {
        let mut app = app();
        camera::Host::view(&mut app).unwrap();
        app.for_video(true).unwrap();
        app.steady(true).unwrap();
        app.start_video().unwrap();
        app.for_video(false).unwrap();
        app.steady(false).unwrap();
        app.all_pixels(true).unwrap();
        let Sight { video, steady, all_pixels, .. } = app.camera.sight;
        assert_eq!((video, steady, all_pixels), (true, true, false));
        app.stop_video().unwrap();
        app.steady(false).unwrap();
        assert!(!app.camera.sight.steady);
    }

    #[test]
    fn a_video_begun_by_an_app_that_says_no_side_is_not_of_every_pixel() {
        let mut app = app();
        camera::Host::view(&mut app).unwrap();
        app.all_pixels(true).unwrap();
        app.start_video().unwrap();
        assert!(!app.camera.sight.video && !app.camera.sight.all_pixels);
    }

    #[test]
    fn a_phone_that_cannot_and_an_app_that_may_not_change_nothing() {
        let mut plain = app();
        plain.camera.cameras =
            Cameras { steady: false, all_pixels: false, four_k: false, ..plain.camera.cameras };
        let mut barred = app();
        barred.needs.clear();
        barred.camera.rate = Some(30);
        for app in [&mut plain, &mut barred] {
            assert!(!app.can_steady().unwrap() && !app.can_all_pixels().unwrap());
            assert!(!app.can_four_k().unwrap());
            app.steady(true).unwrap();
            app.all_pixels(true).unwrap();
            app.four_k(true).unwrap();
            assert_eq!(app.camera.sight, Sight::default());
        }
        barred.for_video(true).unwrap();
        assert!(!barred.camera.sight.video && barred.video_rate().unwrap().is_none());
    }

    #[test]
    fn a_video_is_as_large_as_the_phone_says_or_else_as_its_view() {
        let mut app = app();
        camera::Host::view(&mut app).unwrap();
        assert_eq!((app.video_size().unwrap(), app.video_rate().unwrap()), (None, None));
        app.camera.photo = Some((3472, 4624));
        assert_eq!(app.video_size().unwrap(), Some(FIRST));
        (app.camera.video, app.camera.rate) = (Some((1080, 1920)), Some(30));
        assert_eq!(app.video_size().unwrap(), Some((1080, 1920)));
        assert_eq!(app.video_rate().unwrap(), Some(30));
    }
}
