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
/// and beside the one on its back, a wide one and a light.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "each is there or not")]
pub struct Cameras {
    pub back: bool,
    pub front: bool,
    pub wide: bool,
    pub light: bool,
}

/// What an app sees through its camera: the one on the front or the one on
/// the back, how near, in tenths, how much lighter, in tenths of a stop,
/// where it is to be sharp, the shape of it, across and down, and whether
/// its light is lit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sight {
    pub front: bool,
    pub zoom: u32,
    pub exposure: i32,
    pub focus: Option<Spot>,
    pub shape: (u32, u32),
    pub light: bool,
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

    /// As large as its view: a video is what is shown, frame by frame.
    fn video_size(&mut self) -> wasmtime::Result<Option<(u32, u32)>> {
        let shown = self.camera.photo.and(self.camera.view);
        let view = shown.and_then(|view| self.images.get(view));
        Ok(view.map(|view| (view.width(), view.height())))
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
            let Sight { exposure, shape, .. } = self.camera.sight;
            self.camera.sight = Sight { front, exposure, shape, ..Sight::default() };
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
    /// The camera on the back, as it is, in the light there is.
    fn default() -> Self {
        let (front, light, zoom, exposure) = (false, false, PLAIN, 0);
        Self { front, zoom, exposure, focus: None, shape: WHOLE, light }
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
}

impl AppState {
    fn ask_camera(&mut self, ask: CameraAsk) {
        if self.may("camera") && self.camera.cameras.back && self.requests.camera.len() < MAX_ASKS {
            self.requests.camera.push(ask);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_back_sees_wide_and_near_and_the_front_near() {
        let mut camera = CameraState::default();
        assert_eq!((camera.zooms(), camera.nearest()), (vec![PLAIN], PLAIN));
        camera.cameras = Cameras { back: true, front: true, wide: true, light: true };
        assert_eq!((camera.zooms(), camera.has_light()), (vec![WIDE, PLAIN, NEAR], true));
        camera.sight.front = true;
        assert_eq!((camera.zooms(), camera.has_light()), (vec![PLAIN, NEAR], false));
        camera = CameraState::default();
        camera.cameras.back = true;
        assert_eq!((camera.zooms(), camera.has_light()), (vec![PLAIN, NEAR], false));
    }
}
