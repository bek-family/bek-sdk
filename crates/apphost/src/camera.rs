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

/// The phone's cameras: whether it has one on its back, and on its front.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cameras {
    pub back: bool,
    pub front: bool,
}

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
}

/// The camera as an app has it: the phone's cameras, its view's picture
/// once it asked for it, the camera it uses, its last photo's or video's
/// name, and whether it records.
#[derive(Debug, Default)]
pub struct CameraState {
    pub cameras: Cameras,
    pub view: Option<u32>,
    pub front: bool,
    pub last: Option<String>,
    pub recording: bool,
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
        if !self.camera.recording && self.camera.view.is_some() {
            self.camera.recording = true;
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

    fn recording(&mut self) -> wasmtime::Result<bool> {
        Ok(self.camera.recording)
    }

    fn has_front(&mut self) -> wasmtime::Result<bool> {
        Ok(self.may("camera") && self.camera.cameras.front)
    }

    fn use_front(&mut self, front: bool) -> wasmtime::Result<()> {
        if self.may("camera") && (!front || self.camera.cameras.front) && front != self.camera.front
        {
            self.camera.front = front;
            self.ask_camera(CameraAsk::UseFront(front));
        }
        Ok(())
    }
}

impl AppState {
    fn ask_camera(&mut self, ask: CameraAsk) {
        if self.may("camera") && self.camera.cameras.back && self.requests.camera.len() < MAX_ASKS {
            self.requests.camera.push(ask);
        }
    }
}
