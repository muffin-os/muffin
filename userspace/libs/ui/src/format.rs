//! The forms of numbers, times, dates, and keys that
//! `docs/design/guidelines/writing.md` gives.
//!
//! The system has no setting for a time zone. Thus the functions give each time and
//! each date in UTC.

use std::borrow::Cow;
use std::fmt::Display;
use std::time::{SystemTime, UNIX_EPOCH};

use muffin_settings::{Choice, DateFormat, Key, Modifiers, Shortcut, TimeFormat};

const SECONDS_PER_MINUTE: i64 = 60;
const SECONDS_PER_HOUR: i64 = 60 * SECONDS_PER_MINUTE;
const SECONDS_PER_DAY: i64 = 24 * SECONDS_PER_HOUR;
const DAYS_PER_WEEK: i64 = 7;

pub(crate) const ABBREVIATED_WEEKDAYS: [&str; 7] =
    ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
pub(crate) const ABBREVIATED_MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// For example `82 %` or `4 KB`.
#[must_use]
pub fn number_with_unit(number: impl Display, unit: &str) -> String {
    format!("{number} {unit}")
}

/// For example `14:32` or `2:32 PM`.
#[must_use]
pub fn time(time: SystemTime, format: TimeFormat) -> String {
    UnixSeconds::from(time).time_of_day().text(format)
}

/// For example `Wed 23 Dec`.
#[must_use]
pub fn short_date(time: SystemTime, format: DateFormat) -> String {
    UnixSeconds::from(time).day().short_date(format)
}

/// For example `now`, `1 min ago`, or `Yesterday`. An event more than seven calendar
/// days ago, or one minute or more in the future, has its [short date](short_date).
#[must_use]
pub fn relative_time(event: SystemTime, now: SystemTime, date_format: DateFormat) -> String {
    let [event, now] = [event, now].map(UnixSeconds::from);
    let age_seconds = now.seconds_since(event);
    let calendar_days = now.day().days_since(event.day());
    match (calendar_days, age_seconds) {
        // If the caller reads `now` before a new event gets its time, the event is
        // a little in the future. Thus we also write `now` for it.
        (_, age_seconds) if age_seconds.unsigned_abs() < SECONDS_PER_MINUTE.unsigned_abs() => {
            "now".to_owned()
        }
        (_, SECONDS_PER_MINUTE..SECONDS_PER_HOUR) => {
            format!("{} min ago", age_seconds / SECONDS_PER_MINUTE)
        }
        (0, SECONDS_PER_HOUR..) => match age_seconds / SECONDS_PER_HOUR {
            1 => "1 hour ago".to_owned(),
            hours => format!("{hours} hours ago"),
        },
        (1, _) => "Yesterday".to_owned(),
        (2..=DAYS_PER_WEEK, _) => format!("{calendar_days} days ago"),
        _ => event.day().short_date(date_format),
    }
}

/// For example `Enter`, `Page Up`, or `Z`.
#[must_use]
pub fn key(key: Key) -> Cow<'static, str> {
    match key {
        Key::Character(character) => character.get().to_string().into(),
        Key::Named(named) => named.label().into(),
    }
}

/// The text between two keys in the result of [`shortcut`].
pub const KEY_SEPARATOR: &str = "+";

/// For example `Ctrl+Shift+Z`.
#[must_use]
pub fn shortcut(shortcut: Shortcut) -> String {
    key_names(shortcut).join(KEY_SEPARATOR)
}

/// The names of the keys of a shortcut in the order of [`shortcut`].
#[must_use]
pub fn key_names(shortcut: Shortcut) -> Vec<Cow<'static, str>> {
    key_names_with(shortcut.modifiers, key(shortcut.key))
}

/// The same as [`key_names`] for shortcuts that have only their modifiers in common.
/// `key_name` is the name of their other keys, for example `Arrow`.
#[must_use]
pub fn key_names_with(modifiers: Modifiers, key_name: Cow<'static, str>) -> Vec<Cow<'static, str>> {
    modifiers
        .iter()
        .map(|modifier| Cow::Borrowed(modifier.label()))
        .chain([key_name])
        .collect()
}

#[derive(Clone, Copy)]
struct UnixSeconds(i64);

impl From<SystemTime> for UnixSeconds {
    fn from(time: SystemTime) -> Self {
        Self(match time.duration_since(UNIX_EPOCH) {
            Ok(after) => after.as_secs() as i64,
            // We round down. Otherwise the last second of 1969 is a part of 1970.
            Err(error) => {
                let before = error.duration();
                let started_seconds = before.as_secs() + u64::from(before.subsec_nanos() > 0);
                0_i64.saturating_sub_unsigned(started_seconds)
            }
        })
    }
}

impl UnixSeconds {
    const fn time_of_day(self) -> TimeOfDay {
        let second_of_day = self.0.rem_euclid(SECONDS_PER_DAY);
        TimeOfDay {
            hour: second_of_day / SECONDS_PER_HOUR,
            minute: second_of_day % SECONDS_PER_HOUR / SECONDS_PER_MINUTE,
        }
    }

    const fn day(self) -> UnixDay {
        UnixDay(self.0.div_euclid(SECONDS_PER_DAY))
    }

    const fn seconds_since(self, earlier: Self) -> i64 {
        self.0.saturating_sub(earlier.0)
    }
}

struct TimeOfDay {
    hour: i64,
    minute: i64,
}

impl TimeOfDay {
    fn text(self, format: TimeFormat) -> String {
        let Self { hour, minute } = self;
        match format {
            TimeFormat::Hours24 => format!("{hour:02}:{minute:02}"),
            TimeFormat::Hours12 => {
                let half_of_day = if hour < 12 { "AM" } else { "PM" };
                let hour = if hour % 12 == 0 { 12 } else { hour % 12 };
                format!("{hour}:{minute:02} {half_of_day}")
            }
        }
    }
}

#[derive(Clone, Copy)]
struct UnixDay(i64);

struct GregorianDate {
    year: Year,
    month: Month,
    day_of_month: i64,
}

impl UnixDay {
    const fn days_since(self, earlier: Self) -> i64 {
        self.0 - earlier.0
    }

    fn short_date(self, format: DateFormat) -> String {
        let abbreviated_weekday = self.abbreviated_weekday();
        let GregorianDate {
            year,
            month,
            day_of_month,
        } = self.date();
        let abbreviated_month = month.abbreviation();
        match format {
            DateFormat::WeekdayDayMonth => {
                format!("{abbreviated_weekday} {day_of_month} {abbreviated_month}")
            }
            DateFormat::WeekdayMonthDay => {
                format!("{abbreviated_weekday} {abbreviated_month} {day_of_month}")
            }
            DateFormat::YearMonthDay => {
                let (year_number, month_number) = (year.number(), month.number());
                format!("{year_number:04}-{month_number:02}-{day_of_month:02}")
            }
        }
    }

    const fn abbreviated_weekday(self) -> &'static str {
        const WEEKDAY_INDEX_OF_1970_01_01: i64 = 3;
        let weekday_index = (self.0 + WEEKDAY_INDEX_OF_1970_01_01).rem_euclid(DAYS_PER_WEEK);
        ABBREVIATED_WEEKDAYS[weekday_index as usize]
    }

    fn date(self) -> GregorianDate {
        const YEARS_PER_CYCLE: i64 = 400;
        const DAYS_PER_CYCLE: i64 = 146_097;

        let mut year = Year(1970 + YEARS_PER_CYCLE * self.0.div_euclid(DAYS_PER_CYCLE));
        let mut remaining_days = self.0.rem_euclid(DAYS_PER_CYCLE);
        while remaining_days >= year.day_count() {
            remaining_days -= year.day_count();
            year = year.next();
        }
        let mut month = Month::January;
        while remaining_days >= month.day_count(year) {
            remaining_days -= month.day_count(year);
            month = month.next();
        }
        GregorianDate {
            year,
            month,
            day_of_month: remaining_days + 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Year(i64);

impl Year {
    const fn number(self) -> i64 {
        self.0
    }

    const fn is_leap(self) -> bool {
        self.0 % 4 == 0 && (self.0 % 100 != 0 || self.0 % 400 == 0)
    }

    const fn day_count(self) -> i64 {
        if self.is_leap() { 366 } else { 365 }
    }

    const fn next(self) -> Self {
        Self(self.0 + 1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Month {
    January,
    February,
    March,
    April,
    May,
    June,
    July,
    August,
    September,
    October,
    November,
    December,
}

impl Month {
    const ALL: [Self; 12] = [
        Self::January,
        Self::February,
        Self::March,
        Self::April,
        Self::May,
        Self::June,
        Self::July,
        Self::August,
        Self::September,
        Self::October,
        Self::November,
        Self::December,
    ];

    const fn abbreviation(self) -> &'static str {
        ABBREVIATED_MONTHS[self as usize]
    }

    const fn number(self) -> usize {
        self as usize + 1
    }

    const fn day_count(self, year: Year) -> i64 {
        match self {
            Self::February if year.is_leap() => 29,
            Self::February => 28,
            Self::April | Self::June | Self::September | Self::November => 30,
            _ => 31,
        }
    }

    const fn next(self) -> Self {
        Self::ALL[self.number() % Self::ALL.len()]
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    const UNIX_DAY_2026_12_23: u64 = 20_810;

    fn start_of_day(unix_day: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_hours(24 * unix_day)
    }

    fn time_on_2026_12_23(hour: u64, minute: u64) -> SystemTime {
        start_of_day(UNIX_DAY_2026_12_23) + Duration::from_mins(60 * hour + minute)
    }

    #[test]
    fn given_number_and_unit_when_written_then_space_between() {
        assert_eq!(number_with_unit(82, "%"), "82 %");
        assert_eq!(number_with_unit(4, "KB"), "4 KB");
        assert_eq!(number_with_unit(1.5, "MB"), "1.5 MB");
    }

    #[test]
    fn given_time_when_written_then_form_of_setting() {
        for (hour, minute, hours_24, hours_12) in [
            (14, 32, "14:32", "2:32 PM"),
            (0, 5, "00:05", "12:05 AM"),
            (9, 0, "09:00", "9:00 AM"),
            (11, 59, "11:59", "11:59 AM"),
            (12, 0, "12:00", "12:00 PM"),
            (23, 59, "23:59", "11:59 PM"),
        ] {
            let system_time = time_on_2026_12_23(hour, minute);

            assert_eq!(time(system_time, TimeFormat::Hours24), hours_24);
            assert_eq!(time(system_time, TimeFormat::Hours12), hours_12);
        }
        assert_eq!(
            time(time_on_2026_12_23(14, 32), TimeFormat::default()),
            "14:32"
        );
    }

    #[test]
    fn given_time_when_date_written_then_form_of_setting() {
        let day_in_labels_of_settings = start_of_day(UNIX_DAY_2026_12_23);

        assert_eq!(
            short_date(day_in_labels_of_settings, DateFormat::default()),
            "Wed 23 Dec"
        );
        for format in DateFormat::ALL {
            assert_eq!(
                short_date(day_in_labels_of_settings, *format),
                format.label()
            );
        }
        assert_eq!(
            short_date(UNIX_EPOCH, DateFormat::WeekdayDayMonth),
            "Thu 1 Jan"
        );
        assert_eq!(
            short_date(UNIX_EPOCH, DateFormat::YearMonthDay),
            "1970-01-01"
        );
    }

    #[test]
    fn given_first_day_of_each_month_of_2026_when_date_written_then_names_of_day_and_month() {
        for (unix_day, day_month, month_day) in [
            (20454, "Thu 1 Jan", "Thu Jan 1"),
            (20485, "Sun 1 Feb", "Sun Feb 1"),
            (20513, "Sun 1 Mar", "Sun Mar 1"),
            (20544, "Wed 1 Apr", "Wed Apr 1"),
            (20574, "Fri 1 May", "Fri May 1"),
            (20605, "Mon 1 Jun", "Mon Jun 1"),
            (20635, "Wed 1 Jul", "Wed Jul 1"),
            (20666, "Sat 1 Aug", "Sat Aug 1"),
            (20697, "Tue 1 Sep", "Tue Sep 1"),
            (20727, "Thu 1 Oct", "Thu Oct 1"),
            (20758, "Sun 1 Nov", "Sun Nov 1"),
            (20788, "Tue 1 Dec", "Tue Dec 1"),
        ] {
            let day = start_of_day(unix_day);

            assert_eq!(short_date(day, DateFormat::WeekdayDayMonth), day_month);
            assert_eq!(short_date(day, DateFormat::WeekdayMonthDay), month_day);
        }
    }

    #[test]
    fn given_time_before_1970_when_written_then_last_day_of_1969() {
        let before = UNIX_EPOCH - Duration::from_millis(500);

        assert_eq!(time(before, TimeFormat::Hours24), "23:59");
        assert_eq!(short_date(before, DateFormat::YearMonthDay), "1969-12-31");
        assert_eq!(
            short_date(before, DateFormat::WeekdayDayMonth),
            "Wed 31 Dec"
        );
    }

    #[test]
    fn given_each_day_of_400_years_when_date_calculated_then_equal_to_calendar() {
        let mut unix_day = 0;
        for year in 1970..2370 {
            let is_leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
            let february = if is_leap { 29 } else { 28 };
            let month_lengths = [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
            for (month_index, length_days) in month_lengths.into_iter().enumerate() {
                for day_of_month in 1..=length_days {
                    let date = UnixDay(unix_day).date();

                    assert_eq!(
                        (date.year, date.month, date.day_of_month),
                        (Year(year), Month::ALL[month_index], day_of_month)
                    );
                    unix_day += 1;
                }
            }
        }
    }

    #[test]
    fn given_event_when_relative_time_written_then_words_for_one_week() {
        let now = time_on_2026_12_23(14, 32);
        let minute = Duration::from_mins(1);
        let hour = Duration::from_hours(1);
        let day = 24 * hour;
        let since_midnight = 14 * hour + 32 * minute;

        for (age, expected) in [
            (Duration::ZERO, "now"),
            (Duration::from_secs(59), "now"),
            (minute, "1 min ago"),
            (hour - Duration::from_secs(1), "59 min ago"),
            (hour, "1 hour ago"),
            (2 * hour, "2 hours ago"),
            (since_midnight, "14 hours ago"),
            (since_midnight + minute, "Yesterday"),
            (day + 14 * hour, "Yesterday"),
            (2 * day, "2 days ago"),
            (7 * day, "7 days ago"),
            (7 * day + 14 * hour, "7 days ago"),
            (8 * day, "Tue 15 Dec"),
        ] {
            let relative = relative_time(now - age, now, DateFormat::default());

            assert_eq!(relative, expected, "{age:?}");
        }
    }

    #[test]
    fn given_event_before_midnight_when_less_than_one_hour_ago_then_minutes() {
        let now = time_on_2026_12_23(0, 10);

        let relative = relative_time(now - Duration::from_mins(20), now, DateFormat::default());

        assert_eq!(relative, "20 min ago");
    }

    #[test]
    fn given_event_in_future_when_relative_time_written_then_now_only_in_the_first_minute() {
        let now = time_on_2026_12_23(14, 32);

        for (delay, expected) in [
            (Duration::from_secs(1), "now"),
            (Duration::from_mins(1), "Wed 23 Dec"),
            (Duration::from_hours(24), "Thu 24 Dec"),
        ] {
            let relative = relative_time(now + delay, now, DateFormat::default());

            assert_eq!(relative, expected, "{delay:?}");
        }
    }

    #[test]
    fn given_first_and_last_time_of_the_system_when_written_then_time_and_date() {
        let last_second = Duration::from_secs(i64::MAX.unsigned_abs());
        let first = UNIX_EPOCH - last_second - Duration::from_secs(1);
        let last = UNIX_EPOCH + last_second;

        assert_eq!(time(first, TimeFormat::Hours24), "08:29");
        assert_eq!(time(last, TimeFormat::Hours24), "15:30");
        for (event, now, expected) in [(first, last, "Sun 27 Jan"), (last, first, "Sun 4 Dec")] {
            let relative = relative_time(event, now, DateFormat::WeekdayDayMonth);

            assert_eq!(relative, expected);
        }
    }

    #[test]
    fn given_key_when_written_then_name_of_design() {
        for (id, expected) in [
            ("Enter", "Enter"),
            ("Esc", "Esc"),
            ("Space", "Space"),
            ("Tab", "Tab"),
            ("Home", "Home"),
            ("End", "End"),
            ("PageUp", "Page Up"),
            ("PageDown", "Page Down"),
            ("Delete", "Del"),
            ("F2", "F2"),
            ("z", "Z"),
            ("/", "/"),
        ] {
            let shortcut: Shortcut = id.parse().unwrap();

            assert_eq!(key(shortcut.key), expected);
        }
    }

    #[test]
    fn given_shortcut_when_written_then_plus_between_keys() {
        for (id, expected) in [
            ("Shift+Ctrl+Z", "Ctrl+Shift+Z"),
            ("Super+Space", "Super+Space"),
            ("Alt+PageUp", "Alt+Page Up"),
            ("Ctrl+,", "Ctrl+,"),
            ("F2", "F2"),
        ] {
            assert_eq!(shortcut(id.parse().unwrap()), expected);
        }
    }
}
