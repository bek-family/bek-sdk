//! Calls by an app's own server (`rtc`), for an app whose manifest needs
//! `calls`, and `microphone` to speak on one. The lines are `bek-rtc`'s,
//! each with a thread of its own; what they say waits for the app, and the
//! embedder is told, as of a `socket`'s message. The sound is the
//! embedder's to carry between a line's [`Voice`] and the device, and what
//! is seen between its [`Picture`], the camera and the codec; and so is the
//! ringing.

mod views;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use bek_rtc::{Event, Line, Net, Picture, Pictures, Quality, Servers, State};

pub use bek_rtc::{
    Agreed as CallAgreed, Asked as CallAsked, Carrier as CallCarrier, Coding as CallCoding, FRAME,
    Frame as CallFrame, Picture as CallPicture, Pose as CallPose, RATE as VOICE_RATE, Voice,
};

use crate::bindings::bek::phone::rtc as wit;
use crate::camera::{Cameras, Sight};
use crate::net::Fetches;
use crate::state::AppState;
use views::Views;

/// Lines one app may have open at once: a call, and one that waits.
pub const MAX_LINES: usize = 2;
/// How long it rings for one who does not answer.
pub const RINGS_FOR: Duration = Duration::from_secs(60);
/// The shape of what the camera sees for a call, across and down: a phone's
/// screen is held so.
const TALL: (u32, u32) = (9, 16);
/// The most of a name that is shown as it rings.
const MAX_NAME: usize = 200;

/// Someone who calls the person by the app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ring {
    pub name: String,
    /// Their picture's file, if the app gave one.
    pub picture: Option<PathBuf>,
    pub since: Instant,
}

/// One app's lines, by their numbers, and who calls by it.
#[derive(Default)]
pub struct Lines {
    next: u32,
    open: BTreeMap<u32, Line>,
    ringing: Option<Ring>,
    chosen: Option<bool>,
    /// What its page shows of a line with pictures.
    pub views: Views,
}

impl Lines {
    /// Whether the app has a line open, connected or not yet.
    #[must_use]
    pub fn any(&self) -> bool {
        !self.open.is_empty()
    }

    /// The voices of the line the two are connected on; the newest, when
    /// there are two.
    #[must_use]
    pub fn voice(&self) -> Option<Voice> {
        self.open.values().rev().map(Line::voice).find(Voice::is_connected)
    }

    /// The pictures of the line that has them; the newest's, when there are
    /// two.
    #[must_use]
    pub fn picture(&self) -> Option<Picture> {
        self.open.values().rev().find_map(Line::picture)
    }

    /// The same, of line `id`.
    fn picture_of(&self, id: u32) -> Option<Picture> {
        self.open.get(&id)?.picture()
    }

    /// The number of the line whose pictures those are.
    pub fn pictured(&self) -> Option<u32> {
        let mut lines = self.open.iter().rev();
        lines.find(|(_, line)| line.picture().is_some()).map(|(id, _)| *id)
    }

    /// What the camera is to see for it: none while it is off.
    #[must_use]
    pub fn sight(&self) -> Option<Sight> {
        let picture = self.picture().filter(Picture::is_filmed)?;
        Some(Sight { front: picture.is_front(), shape: TALL, ..Sight::default() })
    }

    /// Who calls at `now`: none once it has rung long enough.
    #[must_use]
    pub fn ringing(&self, now: Instant) -> Option<&Ring> {
        self.ringing.as_ref().filter(|ring| now.duration_since(ring.since) < RINGS_FOR)
    }

    /// The person answered who calls, or did not.
    pub fn choose(&mut self, answered: bool) {
        if self.ringing.take().is_some() {
            self.chosen = Some(answered);
        }
    }

    /// Every line hung up by the person on the device's own screen: the app
    /// hears that they chose so, and that each is closed.
    pub fn hang_up(&mut self) {
        if self.any() {
            self.chosen = Some(false);
        }
        self.open.values().for_each(Line::hang_up);
    }

    fn keep(
        &mut self,
        fetches: &Fetches,
        make: impl FnOnce(Net) -> Result<Line, String>,
    ) -> Result<u32, String> {
        if self.open.len() >= MAX_LINES {
            return Err(format!("{MAX_LINES} lines are open already"));
        }
        let way = fetches.way()?;
        let (arrived, answered) = (way.arrived, way.answered);
        let told = Arc::new(move || {
            arrived.store(true, Ordering::Release);
            answered();
        });
        let line = make(Net { tls: way.tls, carried: way.carried, told })?;
        let id = self.next;
        self.next = self.next.wrapping_add(1);
        self.open.insert(id, line);
        Ok(id)
    }

    /// What line `id` has to say next; after its end the number is
    /// forgotten.
    fn heard(&mut self, id: u32) -> Option<Event> {
        let event = self.open.get(&id)?.heard()?;
        if matches!(event, Event::State(State::Closed | State::Failed)) {
            self.open.remove(&id);
        }
        Some(event)
    }
}

impl From<wit::Servers> for Servers {
    fn from(wit::Servers { urls, username, credential }: wit::Servers) -> Self {
        Self { urls, username, credential }
    }
}

impl From<Event> for wit::Event {
    fn from(event: Event) -> Self {
        match event {
            Event::Described(sdp) => Self::Described(sdp),
            Event::Candidate(way) => Self::Candidate(way),
            Event::State(state) => Self::State(match state {
                State::New => wit::State::New,
                State::Connecting => wit::State::Connecting,
                State::Connected => wit::State::Connected,
                State::Disconnected => wit::State::Disconnected,
                State::Failed => wit::State::Failed,
                State::Closed => wit::State::Closed,
            }),
        }
    }
}

impl wit::Host for AppState {
    fn offer(&mut self, servers: wit::Servers) -> wasmtime::Result<Result<u32, String>> {
        Ok(self.line(|net| Line::offer(&servers.into(), Pictures::None, net)))
    }

    fn answer(
        &mut self,
        offer: String,
        servers: wit::Servers,
    ) -> wasmtime::Result<Result<u32, String>> {
        Ok(self.line(|net| Line::answer(&offer, &servers.into(), Pictures::None, net)))
    }

    fn offer_with_pictures(
        &mut self,
        servers: wit::Servers,
        pictures: wit::Pictures,
    ) -> wasmtime::Result<Result<u32, String>> {
        let pictures = self.pictures(pictures);
        Ok(self.line(|net| Line::offer(&servers.into(), pictures, net)))
    }

    fn answer_with_pictures(
        &mut self,
        offer: String,
        servers: wit::Servers,
        pictures: wit::Pictures,
    ) -> wasmtime::Result<Result<u32, String>> {
        let pictures = self.pictures(pictures);
        Ok(self.line(|net| Line::answer(&offer, &servers.into(), pictures, net)))
    }

    fn film(&mut self, line: u32, on: bool) -> wasmtime::Result<()> {
        if let Some(picture) = self.lines.picture_of(line) {
            picture.film(on);
            self.lines.views.darken_own(&mut self.images);
        }
        Ok(())
    }

    fn film_front(&mut self, line: u32, front: bool) -> wasmtime::Result<()> {
        let Cameras { front: on_front, back, .. } = self.camera.cameras;
        if if front { on_front } else { back } {
            self.lines.picture_of(line).iter().for_each(|picture| picture.use_front(front));
        }
        Ok(())
    }

    fn own_picture(&mut self, line: u32) -> wasmtime::Result<Option<u32>> {
        let films = self.lines.picture_of(line).is_some_and(|it| it.is_filmed());
        Ok(films.then(|| self.lines.views.own(&mut self.images)).flatten())
    }

    fn other_picture(&mut self, line: u32) -> wasmtime::Result<Option<u32>> {
        Ok(self.lines.views.other(line))
    }

    fn answered(&mut self, line: u32, sdp: String) -> wasmtime::Result<Result<(), String>> {
        let none = || format!("no line numbered {line}");
        Ok(self.lines.open.get(&line).ok_or_else(none).and_then(|line| line.answered(&sdp)))
    }

    fn candidate(&mut self, line: u32, candidate: String) -> wasmtime::Result<()> {
        self.on(line, |line| line.candidate(&candidate));
        Ok(())
    }

    fn heard(&mut self, line: u32) -> wasmtime::Result<Option<wit::Event>> {
        let event = self.lines.heard(line);
        self.see_ended();
        Ok(event.map(Into::into))
    }

    fn mute(&mut self, line: u32, on: bool) -> wasmtime::Result<()> {
        self.on(line, |line| line.voice().mute(on));
        Ok(())
    }

    fn speaker(&mut self, line: u32, on: bool) -> wasmtime::Result<()> {
        self.on(line, |line| line.voice().speak_aloud(on));
        Ok(())
    }

    fn muted(&mut self, line: u32) -> wasmtime::Result<bool> {
        Ok(self.lines.open.get(&line).is_some_and(|line| line.voice().is_muted()))
    }

    fn aloud(&mut self, line: u32) -> wasmtime::Result<bool> {
        Ok(self.lines.open.get(&line).is_some_and(|line| line.voice().is_aloud()))
    }

    fn quality(&mut self, line: u32) -> wasmtime::Result<Option<wit::Measure>> {
        let measured = self.lines.open.get(&line).and_then(Line::quality);
        Ok(measured.map(|Quality { round_trip, lost, relayed }| wit::Measure {
            round_trip,
            lost,
            relayed,
        }))
    }

    fn close(&mut self, line: u32) -> wasmtime::Result<()> {
        self.lines.open.remove(&line);
        self.see_ended();
        Ok(())
    }

    fn ring(&mut self, name: String, picture: Option<String>) -> wasmtime::Result<()> {
        if self.may("calls") {
            let name = name.chars().take(MAX_NAME).collect();
            let picture = picture.and_then(|path| self.shared_at(&path));
            self.lines.ringing = Some(Ring { name, picture, since: Instant::now() });
            self.lines.chosen = None;
        }
        Ok(())
    }

    fn quiet(&mut self) -> wasmtime::Result<()> {
        self.lines.ringing = None;
        Ok(())
    }

    fn choice(&mut self) -> wasmtime::Result<Option<bool>> {
        Ok(self.lines.chosen.take())
    }
}

impl AppState {
    fn line(&mut self, make: impl FnOnce(Net) -> Result<Line, String>) -> Result<u32, String> {
        if !self.may("calls") || !self.may("microphone") {
            return Err("the app's manifest does not need calls and microphone".to_owned());
        }
        if !self.recorder.offered {
            return Err("the device has no microphone".to_owned());
        }
        self.lines.keep(&self.fetches, make)
    }

    /// Nothing kept of what was seen on a line that is over.
    fn see_ended(&mut self) {
        let of = self.lines.pictured();
        self.lines.views.keep(of, &mut self.images);
    }

    /// Those pictures of the ones asked for that it may have here.
    fn pictures(&self, asked: wit::Pictures) -> Pictures {
        let Cameras { front, back, .. } = self.camera.cameras;
        match asked {
            wit::Pictures::Both if self.may("camera") && (front || back) => Pictures::Both,
            wit::Pictures::Both | wit::Pictures::Theirs => Pictures::Theirs,
        }
    }

    fn on(&self, line: u32, act: impl FnOnce(&Line)) {
        if let Some(line) = self.lines.open.get(&line) {
            act(line);
        }
    }
}

#[cfg(test)]
mod tests;
