//! Dates and times as an app counts them: a day is its number since
//! 1970-01-01 (negative before it), a month is its year and its number, and
//! a time of day is minutes since midnight; the [`Moment`] it is on the
//! phone's clock; and how each is said in the phone's language
//! ([`Month::said`], [`long`], [`short`], [`clock`], [`length`]).

mod names;

use crate::bek::host::host_api;

pub use names::{length, long, short, week, weekday_name, weekday_short};

/// Minutes in a day.
pub const DAY_MINUTES: u16 = 1440;
/// Milliseconds in a minute and in a day.
pub const MINUTE_MS: i64 = 60_000;
pub const DAY_MS: i64 = 86_400_000;

/// The time on the phone's clock, as now-millis counts, and how many
/// minutes east of UTC the person is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    pub now: i64,
    pub offset: i32,
}

impl Moment {
    /// The moment now.
    #[must_use]
    pub fn read() -> Self {
        Self { now: host_api::now_millis(), offset: host_api::utc_offset() }
    }

    /// The day it is.
    #[must_use]
    pub fn today(self) -> i64 {
        day_at(self.now, self.offset)
    }

    /// The minute of the day it is.
    #[must_use]
    pub fn minute(self) -> u16 {
        minute_at(self.now, self.offset)
    }

    /// The minutes since 1970-01-01, as the person's clock reads them.
    #[must_use]
    pub fn minutes(self) -> i64 {
        self.now.div_euclid(MINUTE_MS) + i64::from(self.offset)
    }

    /// How long it is to the next minute, in milliseconds.
    #[must_use]
    pub fn till_next_minute(self) -> i64 {
        MINUTE_MS - self.now.rem_euclid(MINUTE_MS)
    }

    /// When `day`'s `minute` is, as now-millis counts.
    #[must_use]
    pub fn millis_of(self, day: i64, minute: u16) -> i64 {
        midnight(day, self.offset) + i64::from(minute) * MINUTE_MS
    }
}

/// A day as people write it: its year, its month (1 to 12) and its day
/// of the month (1 to 31).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Date {
    pub year: i64,
    pub month: u32,
    pub day: u32,
}

impl Date {
    /// The date of `day` (Howard Hinnant's `civil_from_days`).
    #[must_use]
    pub fn of(day: i64) -> Self {
        let z = day + 719_468;
        let era = z.div_euclid(146_097);
        let of_era = z - era * 146_097;
        let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
        let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let from_march = (5 * of_year + 2) / 153;
        let day = of_year - (153 * from_march + 2) / 5 + 1;
        let month = if from_march < 10 { from_march + 3 } else { from_march - 9 };
        let year = year_of_era + era * 400 + i64::from(month <= 2);
        Self { year, month: small(month), day: small(day) }
    }

    /// Its number of days since 1970-01-01 (`days_from_civil`).
    #[must_use]
    pub fn day(self) -> i64 {
        let year = if self.month <= 2 { self.year - 1 } else { self.year };
        let era = year.div_euclid(400);
        let year_of_era = year - era * 400;
        let from_march = (i64::from(self.month) + 9) % 12;
        let of_year = (153 * from_march + 2) / 5 + i64::from(self.day) - 1;
        let of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + of_year;
        era * 146_097 + of_era - 719_468
    }
}

/// A month of a year.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Month {
    pub year: i64,
    /// 1 for January, 12 for December.
    pub number: u32,
}

impl Month {
    /// The month `day` is in.
    #[must_use]
    pub fn of(day: i64) -> Self {
        let date = Date::of(day);
        Self { year: date.year, number: date.month }
    }

    /// Its first day.
    #[must_use]
    pub fn first_day(self) -> i64 {
        Date { year: self.year, month: self.number, day: 1 }.day()
    }

    /// How many days it has.
    #[must_use]
    pub fn days(self) -> i64 {
        self.shifted(1).first_day() - self.first_day()
    }

    /// The month `by` months after it (before it, when `by` is negative).
    #[must_use]
    pub fn shifted(self, by: i32) -> Self {
        let index = self.year * 12 + i64::from(self.number) - 1 + i64::from(by);
        Self { year: index.div_euclid(12), number: small(index.rem_euclid(12) + 1) }
    }
}

/// The day of the week of `day`: 0 for Monday, 6 for Sunday.
#[must_use]
pub fn weekday(day: i64) -> usize {
    // 1970-01-01 was a Thursday.
    usize::try_from((day + 3).rem_euclid(7)).unwrap_or(0)
}

/// The Monday of the week `day` is in.
#[must_use]
pub fn monday_of(day: i64) -> i64 {
    day - (day + 3).rem_euclid(7)
}

/// A time of day as a 24-hour clock shows it: "09:05".
#[must_use]
pub fn clock(minute: u16) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

/// The day it is at `millis` (as now-millis counts), `offset` minutes east
/// of UTC.
#[must_use]
pub fn day_at(millis: i64, offset: i32) -> i64 {
    local(millis, offset).div_euclid(DAY_MS)
}

/// The minute of its day it is at `millis`, `offset` minutes east of UTC.
#[must_use]
pub fn minute_at(millis: i64, offset: i32) -> u16 {
    let minute = local(millis, offset).rem_euclid(DAY_MS) / MINUTE_MS;
    u16::try_from(minute).unwrap_or(0)
}

/// When `day` begins, as now-millis counts, `offset` minutes east of UTC.
#[must_use]
pub fn midnight(day: i64, offset: i32) -> i64 {
    day * DAY_MS - i64::from(offset) * MINUTE_MS
}

/// `millis` moved to the person's time zone, `offset` minutes east of UTC.
fn local(millis: i64, offset: i32) -> i64 {
    millis + i64::from(offset) * MINUTE_MS
}

/// A part of a date that is known to be small: a month or a day.
fn small(number: i64) -> u32 {
    u32::try_from(number).unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-11-10, a Tuesday: the day the phone's tests stand still at.
    const TEST_DAY: i64 = 20_767;
    /// 12:00 in Tashkent that day.
    const TEST_MILLIS: i64 = 1_794_294_000_000;

    #[test]
    fn days_and_dates_turn_into_each_other() {
        assert_eq!(Date::of(0), Date { year: 1970, month: 1, day: 1 });
        assert_eq!(Date::of(TEST_DAY), Date { year: 2026, month: 11, day: 10 });
        assert_eq!(Date::of(-1), Date { year: 1969, month: 12, day: 31 });
        for day in [-800_000, -1, 0, 59, 11_016, TEST_DAY, 2_932_896] {
            assert_eq!(Date::of(day).day(), day);
        }
    }

    #[test]
    fn leap_years_have_their_29th_of_february() {
        assert_eq!(Month { year: 2028, number: 2 }.days(), 29);
        assert_eq!(Month { year: 2026, number: 2 }.days(), 28);
        assert_eq!(Month { year: 2000, number: 2 }.days(), 29);
        assert_eq!(Month { year: 2100, number: 2 }.days(), 28);
        assert_eq!(Month { year: 2026, number: 11 }.days(), 30);
        assert_eq!(Month { year: 2026, number: 12 }.days(), 31);
    }

    #[test]
    fn months_turn_across_years() {
        let november = Month { year: 2026, number: 11 };
        assert_eq!(november.shifted(2), Month { year: 2027, number: 1 });
        assert_eq!(november.shifted(-11), Month { year: 2025, number: 12 });
        assert_eq!(november.shifted(0), november);
        assert_eq!(Month::of(TEST_DAY), november);
        assert_eq!(Date::of(november.first_day()).day, 1);
    }

    #[test]
    fn weeks_begin_on_monday() {
        assert_eq!(weekday(TEST_DAY), 1, "a Tuesday");
        assert_eq!(weekday(0), 3, "a Thursday");
        assert_eq!(weekday(-4), 6, "a Sunday");
        assert_eq!(monday_of(TEST_DAY), TEST_DAY - 1);
        assert_eq!(monday_of(-4), -10);
        assert_eq!(weekday(Month { year: 2026, number: 11 }.first_day()), 6);
    }

    #[test]
    fn the_time_is_read_in_the_users_zone() {
        assert_eq!(day_at(TEST_MILLIS, 300), TEST_DAY);
        assert_eq!(minute_at(TEST_MILLIS, 300), 12 * 60);
        assert_eq!(minute_at(TEST_MILLIS, 0), 7 * 60);
        assert_eq!(midnight(TEST_DAY + 1, 300), TEST_MILLIS + 12 * 60 * MINUTE_MS);
        assert_eq!(day_at(TEST_MILLIS + 12 * 60 * MINUTE_MS, 300), TEST_DAY + 1);
        assert_eq!(day_at(-1, 0), -1);
        let moment = Moment { now: TEST_MILLIS + 1500, offset: 300 };
        assert_eq!((moment.today(), moment.minute()), (TEST_DAY, 12 * 60));
        assert_eq!(moment.till_next_minute(), 58_500);
        assert_eq!(moment.millis_of(TEST_DAY, 12 * 60), TEST_MILLIS);
    }

    #[test]
    fn a_clock_shows_hours_and_minutes_in_two_digits() {
        assert_eq!([0, 545, 1439].map(clock), ["00:00", "09:05", "23:59"]);
    }
}
