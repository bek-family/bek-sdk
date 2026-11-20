//! What the phone gives an app more than bek-host does: notifications,
//! wakes, calls, messages, its place, contacts, alarms, the shared files,
//! the camera, sound and video.
//!
//! The services behind them come in the next sprints (docs/plan.md, R3 and
//! R4). Until then each answers as a phone without that service would:
//! nothing to list, nothing done, and `false` where the app asks whether
//! it worked.

use crate::bindings::bek::phone::{
    alarm, audio, background, camera, contacts, files, location, messaging, notify, telephony,
    video,
};
use crate::state::{AlarmRequest, AlarmState, AppState, Notice};

impl notify::Host for AppState {
    fn post(&mut self, title: String, text: String) -> wasmtime::Result<u32> {
        if !self.may("notify") {
            self.requests.logs.push(NOT_NOTIFY.to_owned());
            return Ok(0);
        }
        self.posted += 1;
        let (title, text) = (cut(title, MAX_TITLE), cut(text, MAX_TEXT));
        self.requests.notices.push(Notice::Post { id: self.posted, title, text });
        Ok(self.posted)
    }

    fn cancel(&mut self, id: u32) -> wasmtime::Result<()> {
        if self.may("notify") {
            self.requests.notices.push(Notice::Cancel { id });
        }
        Ok(())
    }
}

/// What an app that may not notify is told, in its log, when it tries.
const NOT_NOTIFY: &str = "notify: not posted: the app's manifest does not need notify";
/// The most of a notification's title and of its text the phone keeps.
const MAX_TITLE: usize = 256;
const MAX_TEXT: usize = 2048;

/// `text` cut to at most `max` bytes, at a character's edge.
fn cut(mut text: String, max: usize) -> String {
    text.truncate(text.floor_char_boundary(max));
    text
}

impl background::Host for AppState {
    fn wake_at(&mut self, at_millis: i64) -> wasmtime::Result<()> {
        if self.may("background") {
            self.requests.wake_at = Some(at_millis.max(0));
        }
        Ok(())
    }

    fn woken(&mut self) -> wasmtime::Result<bool> {
        Ok(self.woken)
    }
}

impl telephony::Host for AppState {
    fn dial(&mut self, number: String) -> wasmtime::Result<()> {
        self.requests.logs.push(format!("dial: {number}"));
        Ok(())
    }

    fn history(&mut self) -> wasmtime::Result<Vec<telephony::Call>> {
        Ok(Vec::new())
    }
}

impl messaging::Host for AppState {
    fn list(&mut self) -> wasmtime::Result<Vec<messaging::Message>> {
        Ok(Vec::new())
    }

    fn send(&mut self, _number: String, _text: String) -> wasmtime::Result<()> {
        Ok(())
    }
}

impl location::Host for AppState {
    fn position(&mut self) -> wasmtime::Result<Option<location::Place>> {
        Ok(None)
    }
}

impl contacts::Host for AppState {
    fn list(&mut self) -> wasmtime::Result<Vec<contacts::Contact>> {
        Ok(Vec::new())
    }

    fn save(&mut self, _name: String, _number: String) -> wasmtime::Result<()> {
        Ok(())
    }

    fn remove(&mut self, _number: String) -> wasmtime::Result<()> {
        Ok(())
    }
}

impl alarm::Host for AppState {
    fn ring(&mut self, label: String) -> wasmtime::Result<bool> {
        if !self.may("alarm") {
            return Ok(false);
        }
        self.requests.alarm.push(AlarmRequest::Ring { label: cut(label, MAX_TITLE) });
        Ok(true)
    }

    fn snoozed(&mut self) -> wasmtime::Result<Option<i64>> {
        Ok(self.alarm.snoozed)
    }

    fn dismiss(&mut self) -> wasmtime::Result<()> {
        if self.may("alarm") {
            self.requests.alarm.push(AlarmRequest::Dismiss);
            self.alarm = AlarmState::default();
        }
        Ok(())
    }

    fn set(&mut self, at_millis: i64, label: String) -> wasmtime::Result<bool> {
        if !self.may("alarm") {
            return Ok(false);
        }
        let at_millis = at_millis.max(0);
        self.requests.alarm.push(AlarmRequest::Set { at_millis, label: cut(label, MAX_TITLE) });
        self.alarm.next = (at_millis > 0).then_some(at_millis);
        Ok(at_millis > 0)
    }

    fn next(&mut self) -> wasmtime::Result<Option<i64>> {
        Ok(self.alarm.next)
    }
}

impl files::Host for AppState {
    fn list(&mut self, _path: String) -> wasmtime::Result<Vec<files::Entry>> {
        Ok(Vec::new())
    }

    fn read(&mut self, _path: String) -> wasmtime::Result<Option<Vec<u8>>> {
        Ok(None)
    }

    fn write(&mut self, _path: String, _data: Vec<u8>) -> wasmtime::Result<bool> {
        Ok(false)
    }

    fn make_folder(&mut self, _path: String) -> wasmtime::Result<bool> {
        Ok(false)
    }

    fn remove(&mut self, _path: String) -> wasmtime::Result<bool> {
        Ok(false)
    }

    fn read_part(
        &mut self,
        _path: String,
        _from: u64,
        _len: u32,
    ) -> wasmtime::Result<Option<Vec<u8>>> {
        Ok(None)
    }

    fn image(&mut self, _path: String, _max: u32, _into: u32) -> wasmtime::Result<Option<u32>> {
        Ok(None)
    }
}

impl camera::Host for AppState {
    fn view(&mut self) -> wasmtime::Result<Option<u32>> {
        Ok(None)
    }

    fn take(&mut self) -> wasmtime::Result<()> {
        Ok(())
    }

    fn last(&mut self) -> wasmtime::Result<Option<String>> {
        Ok(None)
    }

    fn start_video(&mut self) -> wasmtime::Result<()> {
        Ok(())
    }

    fn stop_video(&mut self) -> wasmtime::Result<()> {
        Ok(())
    }

    fn recording(&mut self) -> wasmtime::Result<bool> {
        Ok(false)
    }

    fn has_front(&mut self) -> wasmtime::Result<bool> {
        Ok(false)
    }

    fn use_front(&mut self, _front: bool) -> wasmtime::Result<()> {
        Ok(())
    }
}

impl audio::Host for AppState {
    fn play(&mut self, _path: String) -> wasmtime::Result<bool> {
        Ok(false)
    }

    fn stop(&mut self) -> wasmtime::Result<()> {
        Ok(())
    }

    fn playing(&mut self) -> wasmtime::Result<Option<String>> {
        Ok(None)
    }

    fn pause(&mut self) -> wasmtime::Result<()> {
        Ok(())
    }

    fn resume(&mut self) -> wasmtime::Result<()> {
        Ok(())
    }

    fn paused(&mut self) -> wasmtime::Result<bool> {
        Ok(false)
    }

    fn position(&mut self) -> wasmtime::Result<u32> {
        Ok(0)
    }

    fn duration(&mut self) -> wasmtime::Result<u32> {
        Ok(0)
    }

    fn seek(&mut self, _ms: u32) -> wasmtime::Result<()> {
        Ok(())
    }
}

impl video::Host for AppState {
    fn play(&mut self, _path: String) -> wasmtime::Result<()> {
        Ok(())
    }

    fn view(&mut self) -> wasmtime::Result<Option<u32>> {
        Ok(None)
    }

    fn playing(&mut self) -> wasmtime::Result<bool> {
        Ok(false)
    }

    fn stop(&mut self) -> wasmtime::Result<()> {
        Ok(())
    }
}
