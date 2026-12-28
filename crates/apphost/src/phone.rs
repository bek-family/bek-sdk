//! What the phone gives an app more than bek-host does: notifications,
//! wakes and alarms (calls, messages, contacts and the phone's place are in
//! `calls`; the shared files in `files`; the camera in `camera`; sound and
//! video in `media`).

use crate::bindings::bek::phone::{alarm, background, notify};
use crate::state::{AlarmAnswer, AlarmManner, AlarmRequest, AlarmState, AppState, Notice};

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

    fn hush(&mut self, until_millis: i64) -> wasmtime::Result<()> {
        if self.may("notify") {
            self.requests.hush = Some(until_millis.max(0));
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
pub(crate) fn cut(mut text: String, max: usize) -> String {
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

/// The longest a snooze waits, in minutes.
const MAX_SNOOZE: u8 = 60;

impl From<alarm::Manner> for AlarmManner {
    fn from(manner: alarm::Manner) -> Self {
        Self {
            timer: manner.kind == alarm::Kind::Timer,
            detail: cut(manner.detail, MAX_TITLE),
            tone: cut(manner.tone, MAX_TITLE),
            buzzes: manner.buzzes,
            snooze_minutes: manner.snooze_minutes.clamp(1, MAX_SNOOZE),
        }
    }
}

impl From<AlarmAnswer> for alarm::Answer {
    fn from(answer: AlarmAnswer) -> Self {
        match answer {
            AlarmAnswer::Stop => alarm::Answer::Stop,
            AlarmAnswer::Again => alarm::Answer::Again,
            AlarmAnswer::MinuteMore => alarm::Answer::MinuteMore,
            AlarmAnswer::Rest => alarm::Answer::Rest,
        }
    }
}

impl AppState {
    /// Its alarm rung now in `manner`; whether it may.
    fn ring_alarm(&mut self, label: String, manner: AlarmManner) -> bool {
        let may = self.may("alarm");
        if may {
            let label = cut(label, MAX_TITLE);
            self.requests.alarm.push(AlarmRequest::Ring { label, manner });
        }
        may
    }

    /// Its alarm set to ring at `at_millis` in `manner`, or taken away at
    /// 0; whether one is set.
    fn set_alarm(&mut self, at_millis: i64, label: String, manner: AlarmManner) -> bool {
        if !self.may("alarm") {
            return false;
        }
        let (at_millis, label) = (at_millis.max(0), cut(label, MAX_TITLE));
        self.requests.alarm.push(AlarmRequest::Set { at_millis, label, manner });
        self.alarm.next = (at_millis > 0).then_some(at_millis);
        at_millis > 0
    }
}

impl alarm::Host for AppState {
    fn ring(&mut self, label: String) -> wasmtime::Result<bool> {
        Ok(self.ring_alarm(label, AlarmManner::default()))
    }

    fn ring_as(&mut self, label: String, manner: alarm::Manner) -> wasmtime::Result<bool> {
        Ok(self.ring_alarm(label, manner.into()))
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
        Ok(self.set_alarm(at_millis, label, AlarmManner::default()))
    }

    fn set_as(
        &mut self,
        at_millis: i64,
        label: String,
        manner: alarm::Manner,
    ) -> wasmtime::Result<bool> {
        Ok(self.set_alarm(at_millis, label, manner.into()))
    }

    fn next(&mut self) -> wasmtime::Result<Option<i64>> {
        Ok(self.alarm.next)
    }

    fn answered(&mut self) -> wasmtime::Result<Option<alarm::Answer>> {
        Ok(self.answered.take().map(Into::into))
    }

    fn try_tone(&mut self, tone: String) -> wasmtime::Result<()> {
        if self.may("alarm") {
            self.requests.alarm.push(AlarmRequest::Try(cut(tone, MAX_TITLE)));
        }
        Ok(())
    }
}
