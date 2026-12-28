//! The names of the months and the weekdays, and dates put together, in the
//! phone's languages: English for one that is none of them.

use super::{Date, Month, weekday};
use crate::i18n::language;

/// Minutes in an hour, and in a day.
const HOUR: i64 = 60;
const DAY: i64 = 24 * HOUR;

/// A language's names and how it puts a date together.
struct Names {
    /// The months, January first, standing alone ("Ноябрь 2026"), and in a
    /// date ("10 ноября").
    months: [&'static str; 12],
    dated: [&'static str; 12],
    /// The weekdays, Monday first, whole and short.
    weekdays: [&'static str; 7],
    short: [&'static str; 7],
    /// Days of a month, "10" or "9–15", with its name in a date.
    date: fn(days: &str, month: &str) -> String,
    /// What a day, an hour and a minute are counted in: one of them, and
    /// more. Where a word would change with what is said around it, short.
    counted: [[&'static str; 2]; 3],
}

const ENGLISH_MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

static ENGLISH: Names = Names {
    months: ENGLISH_MONTHS,
    dated: ENGLISH_MONTHS,
    weekdays: ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"],
    short: ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"],
    date: |days, month| format!("{month} {days}"),
    counted: [["day", "days"], ["hour", "hours"], ["minute", "minutes"]],
};

static UZBEK: Names = Names {
    months: [
        "Yanvar", "Fevral", "Mart", "Aprel", "May", "Iyun", "Iyul", "Avgust", "Sentabr", "Oktabr",
        "Noyabr", "Dekabr",
    ],
    dated: [
        "yanvar", "fevral", "mart", "aprel", "may", "iyun", "iyul", "avgust", "sentabr", "oktabr",
        "noyabr", "dekabr",
    ],
    weekdays: ["Dushanba", "Seshanba", "Chorshanba", "Payshanba", "Juma", "Shanba", "Yakshanba"],
    short: ["Du", "Se", "Ch", "Pa", "Ju", "Sh", "Ya"],
    date: |days, month| format!("{days}-{month}"),
    counted: [["kun"; 2], ["soat"; 2], ["daqiqa"; 2]],
};

static RUSSIAN: Names = Names {
    months: [
        "Январь",
        "Февраль",
        "Март",
        "Апрель",
        "Май",
        "Июнь",
        "Июль",
        "Август",
        "Сентябрь",
        "Октябрь",
        "Ноябрь",
        "Декабрь",
    ],
    dated: [
        "января",
        "февраля",
        "марта",
        "апреля",
        "мая",
        "июня",
        "июля",
        "августа",
        "сентября",
        "октября",
        "ноября",
        "декабря",
    ],
    weekdays: ["Понедельник", "Вторник", "Среда", "Четверг", "Пятница", "Суббота", "Воскресенье"],
    short: ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"],
    date: |days, month| format!("{days} {month}"),
    counted: [["д."; 2], ["ч"; 2], ["мин"; 2]],
};

/// The names in `language` ("uz").
fn names_in(language: &str) -> &'static Names {
    match language {
        "uz" => &UZBEK,
        "ru" => &RUSSIAN,
        _ => &ENGLISH,
    }
}

impl Names {
    fn month(&self, month: Month) -> String {
        format!("{} {}", self.months[index(month.number)], month.year)
    }

    fn short_date(&self, day: i64) -> String {
        let date = Date::of(day);
        (self.date)(&date.day.to_string(), self.dated[index(date.month)])
    }

    fn long_date(&self, day: i64) -> String {
        format!("{}, {}", self.weekdays[weekday(day)], self.short_date(day))
    }

    fn week(&self, monday: i64) -> String {
        let (from, to) = (Date::of(monday), Date::of(monday + 6));
        if from.month != to.month {
            return format!("{} – {}", self.short_date(monday), self.short_date(monday + 6));
        }
        (self.date)(&format!("{}–{}", from.day, to.day), self.dated[index(from.month)])
    }

    fn months_of_week(&self, monday: i64) -> String {
        let name = |day: i64| self.months[index(Date::of(day).month)];
        let (from, to) = (name(monday), name(monday + 6));
        if from == to { from.to_owned() } else { format!("{from} – {to}") }
    }
}

impl Names {
    /// `minutes` in days, hours and minutes; of days, the minutes no longer
    /// matter.
    fn length(&self, minutes: i64) -> String {
        let (days, hours) = (minutes / DAY, minutes % DAY / HOUR);
        let minutes = if days > 0 { 0 } else { minutes % HOUR };
        let said = [days, hours, minutes].into_iter().zip(&self.counted);
        let said = said.filter(|(count, _)| *count > 0);
        let parts =
            said.map(|(count, forms)| format!("{count} {}", forms[usize::from(count != 1)]));
        parts.collect::<Vec<_>>().join(" ")
    }
}

impl Month {
    /// It and its year, in the phone's language: "November 2026".
    #[must_use]
    pub fn said(self) -> String {
        names_in(&language()).month(self)
    }

    /// The months the week from `monday` on is in: "November", or "November
    /// – December".
    #[must_use]
    pub fn of_week(monday: i64) -> String {
        names_in(&language()).months_of_week(monday)
    }
}

/// A day of its month: "November 10".
#[must_use]
pub fn short(day: i64) -> String {
    names_in(&language()).short_date(day)
}

/// A day with its weekday: "Tuesday, November 10".
#[must_use]
pub fn long(day: i64) -> String {
    names_in(&language()).long_date(day)
}

/// The week from `monday` on: "November 23–29", or "November 30 – December
/// 6".
#[must_use]
pub fn week(monday: i64) -> String {
    names_in(&language()).week(monday)
}

/// A weekday, counted from Monday: "Tuesday".
#[must_use]
pub fn weekday_name(weekday: usize) -> &'static str {
    names_in(&language()).weekdays[weekday % 7]
}

/// The same, short: "Tu".
#[must_use]
pub fn weekday_short(weekday: usize) -> &'static str {
    names_in(&language()).short[weekday % 7]
}

/// How long `minutes` are: "1 hour 40 minutes".
#[must_use]
pub fn length(minutes: i64) -> String {
    names_in(&language()).length(minutes)
}

/// The place of a month, 1 to 12, in a list of twelve.
fn index(number: u32) -> usize {
    usize::try_from(number.clamp(1, 12) - 1).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-11-10, a Tuesday.
    const TUESDAY: i64 = 20_767;

    #[test]
    fn a_date_is_said_in_each_language_its_own_way() {
        let said = |language| {
            let names = names_in(language);
            [names.long_date(TUESDAY), names.month(Month::of(TUESDAY)), names.week(TUESDAY - 1)]
        };
        assert_eq!(said("en"), ["Tuesday, November 10", "November 2026", "November 9–15"]);
        assert_eq!(said("uz"), ["Seshanba, 10-noyabr", "Noyabr 2026", "9–15-noyabr"]);
        assert_eq!(said("ru"), ["Вторник, 10 ноября", "Ноябрь 2026", "9–15 ноября"]);
        assert_eq!(said("de"), said("en"));
    }

    #[test]
    fn a_week_across_two_months_names_both() {
        let monday = TUESDAY + 20;
        assert_eq!(names_in("uz").week(monday), "30-noyabr – 6-dekabr");
        assert_eq!(names_in("en").months_of_week(monday), "November – December");
        assert_eq!(names_in("en").months_of_week(TUESDAY - 1), "November");
    }

    #[test]
    fn a_length_is_counted_in_days_hours_and_minutes() {
        let said = |language, minutes| names_in(language).length(minutes);
        assert_eq!(said("en", 100), "1 hour 40 minutes");
        assert_eq!(said("uz", 100), "1 soat 40 daqiqa");
        assert_eq!(said("ru", 121), "2 ч 1 мин");
        assert_eq!(said("en", 3 * DAY + 61), "3 days 1 hour", "of days, no minutes");
    }
}
