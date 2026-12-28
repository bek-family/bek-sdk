//! When something was, as a phone's lists say it: its time when it was
//! today, "Yesterday", its weekday while that is enough to tell, else its
//! day and month ([`date`](crate::date) has their names). Today and
//! yesterday are the app's words, in its translations: `when-today` and
//! `when-yesterday`.
//!
//! And how long something went on, a call or a recording, briefly in a list
//! and in full on its page (`brief-minutes`, `brief-seconds`,
//! `full-minutes`, `full-seconds`, each given `$count`).

use crate::date::{Moment, clock, day_at, minute_at, short, weekday, weekday_name};
use crate::i18n::{t, t_with};

/// For how many days a weekday tells which one it was.
const WEEKDAYS: i64 = 7;

impl Moment {
    /// How many days ago `at_millis` was, by the calendar: 0 for today.
    #[must_use]
    pub fn days_since(self, at_millis: i64) -> i64 {
        self.today() - day_at(at_millis, self.offset)
    }

    /// The clock's time at `at_millis`: "07:05".
    #[must_use]
    pub fn time(self, at_millis: i64) -> String {
        clock(minute_at(at_millis, self.offset))
    }

    /// The day `at_millis` was on.
    #[must_use]
    pub fn day(self, at_millis: i64) -> Day {
        let day = day_at(at_millis, self.offset);
        match self.days_since(at_millis) {
            0 => Day::Today,
            1 => Day::Yesterday,
            2..WEEKDAYS => Day::Lately(day),
            _ => Day::Other(day),
        }
    }

    /// When `at_millis` was, in a list's few words: "14:05", "Yesterday",
    /// "Tuesday", "November 5".
    #[must_use]
    pub fn said(self, at_millis: i64) -> String {
        match self.day(at_millis) {
            Day::Today => self.time(at_millis),
            day => day.said(),
        }
    }
}

/// A day, as a list says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Day {
    Today,
    Yesterday,
    /// One of the few days before, which its weekday tells.
    Lately(i64),
    Other(i64),
}

impl Day {
    /// The day in words, as over what was on it.
    #[must_use]
    pub fn said(self) -> String {
        match self {
            Day::Today => t("when-today"),
            Day::Yesterday => t("when-yesterday"),
            Day::Lately(day) => weekday_name(weekday(day)).to_owned(),
            Day::Other(day) => short(day),
        }
    }
}

const SECONDS_PER_MINUTE: u32 = 60;

/// How long `seconds` are, in a list's few words: "4 min", "45 s".
#[must_use]
pub fn briefly(seconds: u32) -> String {
    match seconds / SECONDS_PER_MINUTE {
        0 => counted("brief-seconds", seconds),
        minutes => counted("brief-minutes", minutes),
    }
}

/// How long `seconds` are, in full: "4 minutes 12 seconds".
#[must_use]
pub fn fully(seconds: u32) -> String {
    match (seconds / SECONDS_PER_MINUTE, seconds % SECONDS_PER_MINUTE) {
        (0, seconds) => counted("full-seconds", seconds),
        (minutes, 0) => counted("full-minutes", minutes),
        (minutes, seconds) => {
            [counted("full-minutes", minutes), counted("full-seconds", seconds)].join(" ")
        }
    }
}

fn counted(key: &str, count: u32) -> String {
    t_with(key, &[("count", count.into())])
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 3_600_000;
    /// 2026-11-10, a Tuesday, 07:00 UTC: noon in Tashkent.
    const NOON: Moment = Moment { now: 1_794_294_000_000, offset: 300 };

    #[test]
    fn a_time_is_the_phones_own() {
        assert_eq!(NOON.time(NOON.now - 2 * HOUR), "10:00");
        let greenwich = Moment { offset: 0, ..NOON };
        assert_eq!(greenwich.time(NOON.now + 90_000), "07:01");
    }

    #[test]
    fn a_day_is_said_by_how_long_ago_it_was() {
        let today = NOON.today();
        let ago = |hours: i64| NOON.day(NOON.now - hours * HOUR);
        assert_eq!((ago(12), ago(13), ago(36)), (Day::Today, Day::Yesterday, Day::Yesterday));
        assert_eq!((ago(37), ago(6 * 24)), (Day::Lately(today - 2), Day::Lately(today - 6)));
        assert_eq!(ago(7 * 24), Day::Other(today - 7));
        assert_eq!(NOON.days_since(NOON.now - 13 * HOUR), 1);
    }
}
