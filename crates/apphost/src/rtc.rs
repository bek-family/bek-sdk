//! Voice calls by an app's own server (`rtc`), for an app whose manifest
//! needs `calls`, and `microphone` to speak on one. The lines are
//! `bek-rtc`'s, each with a thread of its own; what they say waits for the
//! app, and the embedder is told, as of a `socket`'s message. The sound is
//! the embedder's to carry between a line's [`Voice`] and the device, and
//! so is the ringing.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use bek_rtc::{Event, Line, Net, Quality, Servers, State};

pub use bek_rtc::{FRAME, RATE as VOICE_RATE, Voice};

use crate::bindings::bek::phone::rtc as wit;
use crate::net::Fetches;
use crate::state::AppState;

/// Lines one app may have open at once: a call, and one that waits.
pub const MAX_LINES: usize = 2;
/// How long it rings for one who does not answer.
pub const RINGS_FOR: Duration = Duration::from_secs(60);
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
        Ok(self.line(|net| Line::offer(&servers.into(), net)))
    }

    fn answer(
        &mut self,
        offer: String,
        servers: wit::Servers,
    ) -> wasmtime::Result<Result<u32, String>> {
        Ok(self.line(|net| Line::answer(&offer, &servers.into(), net)))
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
        Ok(self.lines.heard(line).map(Into::into))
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

    fn on(&self, line: u32, act: impl FnOnce(&Line)) {
        if let Some(line) = self.lines.open.get(&line) {
            act(line);
        }
    }
}

#[cfg(test)]
mod tests;
