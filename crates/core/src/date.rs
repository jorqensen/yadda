//! Minimal calendar types and a strftime-style formatter, with no dependencies.
//!
//! `snippets-core` is platform-free, so it never reads the clock itself: the caller passes
//! the current local time in [`crate::Context`].

use std::fmt::Write;

/// A valid calendar date (proleptic Gregorian).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    year: i32,
    month: u8,
    day: u8,
}

impl Date {
    /// Returns `None` if the date doesn't exist (e.g. February 30th).
    pub fn new(year: i32, month: u8, day: u8) -> Option<Self> {
        let valid = (1..=12).contains(&month) && day >= 1 && day <= days_in_month(year, month);
        valid.then_some(Self { year, month, day })
    }

    pub fn year(self) -> i32 {
        self.year
    }

    pub fn month(self) -> u8 {
        self.month
    }

    pub fn day(self) -> u8 {
        self.day
    }

    /// 0 = Monday … 6 = Sunday.
    pub fn weekday(self) -> usize {
        // 1970-01-01 was a Thursday (index 3).
        (self.days_since_epoch() + 3).rem_euclid(7) as usize
    }

    /// Day of the year, 1-based.
    fn ordinal(self) -> u16 {
        let before: u16 = (1..self.month)
            .map(|m| u16::from(days_in_month(self.year, m)))
            .sum();
        before + u16::from(self.day)
    }

    /// Days since 1970-01-01 (Howard Hinnant's `days_from_civil`).
    pub(crate) fn days_since_epoch(self) -> i64 {
        let (m, d) = (i64::from(self.month), i64::from(self.day));
        let y = i64::from(self.year) - i64::from(m <= 2);
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let mp = (m + 9) % 12;
        let doy = (153 * mp + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    /// The inverse of `days_since_epoch` (Howard Hinnant's `civil_from_days`).
    pub(crate) fn from_days_since_epoch(days: i64) -> Option<Self> {
        let z = days.checked_add(719_468)?;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + i64::from(month <= 2);
        Self::new(i32::try_from(year).ok()?, month as u8, day as u8)
    }

    /// `days` later (or earlier, if negative). `None` past the supported range.
    pub fn add_days(self, days: i64) -> Option<Self> {
        Self::from_days_since_epoch(self.days_since_epoch().checked_add(days)?)
    }

    /// `months` later (or earlier). The day is kept where the month has it, otherwise it's
    /// the month's last day (January 31st plus one month is February 28th or 29th).
    pub(crate) fn add_months(self, months: i64) -> Option<Self> {
        let index = i64::from(self.year)
            .checked_mul(12)?
            .checked_add(i64::from(self.month) - 1)?
            .checked_add(months)?;
        let year = i32::try_from(index.div_euclid(12)).ok()?;
        let month = (index.rem_euclid(12) + 1) as u8;
        Self::new(year, month, self.day.min(days_in_month(year, month)))
    }

    /// Parses `YYYY-MM-DD`, ignoring surrounding whitespace. Single-digit months and days
    /// are accepted (`2026-1-5`).
    pub fn parse_iso(s: &str) -> Option<Self> {
        fn number<T: std::str::FromStr>(
            part: &str,
            len: std::ops::RangeInclusive<usize>,
        ) -> Option<T> {
            let ok = len.contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit());
            ok.then(|| part.parse().ok()).flatten()
        }
        let mut parts = s.trim().split('-');
        let (y, m, d) = (parts.next()?, parts.next()?, parts.next()?);
        if parts.next().is_some() {
            return None;
        }
        Self::new(number(y, 4..=4)?, number(m, 1..=2)?, number(d, 1..=2)?)
    }
}

impl std::fmt::Display for Date {
    /// `YYYY-MM-DD`, the form [`Date::parse_iso`] reads.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// A local date and time, to the second.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DateTime {
    date: Date,
    hour: u8,
    minute: u8,
    second: u8,
}

impl DateTime {
    /// Returns `None` if the time is out of range.
    pub fn new(date: Date, hour: u8, minute: u8, second: u8) -> Option<Self> {
        let valid = hour < 24 && minute < 60 && second < 60;
        valid.then_some(Self {
            date,
            hour,
            minute,
            second,
        })
    }

    /// Midnight at the start of `date`.
    pub fn midnight(date: Date) -> Self {
        Self {
            date,
            hour: 0,
            minute: 0,
            second: 0,
        }
    }

    /// The same time on another day.
    pub(crate) fn on(self, date: Date) -> Self {
        Self { date, ..self }
    }

    pub fn date(self) -> Date {
        self.date
    }

    pub fn hour(self) -> u8 {
        self.hour
    }

    pub fn minute(self) -> u8 {
        self.minute
    }

    pub fn second(self) -> u8 {
        self.second
    }
}

fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

const WEEKDAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

const MONTHS: [&str; 12] = [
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

/// A pre-parsed strftime-style format.
///
/// Supported: `%Y %y %m %d %e %H %I %M %S %p %A %a %B %b %j %%`. Names are English.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DateFormat {
    items: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Item {
    Literal(String),
    Year,
    Year2,
    Month,
    Day,
    DaySpace,
    Hour24,
    Hour12,
    Minute,
    Second,
    AmPm,
    WeekdayLong,
    WeekdayShort,
    MonthLong,
    MonthShort,
    Ordinal,
}

impl DateFormat {
    /// On error, returns the offending specifier (e.g. `"%Q"`, or `"%"` at the end).
    pub fn parse(src: &str) -> Result<Self, String> {
        let mut items = Vec::new();
        let mut literal = String::new();
        let mut chars = src.chars();
        while let Some(c) = chars.next() {
            if c != '%' {
                literal.push(c);
                continue;
            }
            let item = match chars.next() {
                Some('%') => {
                    literal.push('%');
                    continue;
                }
                Some('Y') => Item::Year,
                Some('y') => Item::Year2,
                Some('m') => Item::Month,
                Some('d') => Item::Day,
                Some('e') => Item::DaySpace,
                Some('H') => Item::Hour24,
                Some('I') => Item::Hour12,
                Some('M') => Item::Minute,
                Some('S') => Item::Second,
                Some('p') => Item::AmPm,
                Some('A') => Item::WeekdayLong,
                Some('a') => Item::WeekdayShort,
                Some('B') => Item::MonthLong,
                Some('b') => Item::MonthShort,
                Some('j') => Item::Ordinal,
                Some(other) => return Err(format!("%{other}")),
                None => return Err("%".to_owned()),
            };
            if !literal.is_empty() {
                items.push(Item::Literal(std::mem::take(&mut literal)));
            }
            items.push(item);
        }
        if !literal.is_empty() {
            items.push(Item::Literal(literal));
        }
        Ok(Self { items })
    }

    /// `%Y-%m-%d`
    pub fn default_date() -> Self {
        let dash = || Item::Literal("-".to_owned());
        Self {
            items: vec![Item::Year, dash(), Item::Month, dash(), Item::Day],
        }
    }

    /// `%H:%M`
    pub fn default_time() -> Self {
        Self {
            items: vec![Item::Hour24, Item::Literal(":".to_owned()), Item::Minute],
        }
    }

    /// The format string, as [`Self::parse`] reads it.
    pub fn to_source(&self) -> String {
        let mut out = String::new();
        for item in &self.items {
            let spec = match item {
                Item::Literal(s) => {
                    out.push_str(&s.replace('%', "%%"));
                    continue;
                }
                Item::Year => "%Y",
                Item::Year2 => "%y",
                Item::Month => "%m",
                Item::Day => "%d",
                Item::DaySpace => "%e",
                Item::Hour24 => "%H",
                Item::Hour12 => "%I",
                Item::Minute => "%M",
                Item::Second => "%S",
                Item::AmPm => "%p",
                Item::WeekdayLong => "%A",
                Item::WeekdayShort => "%a",
                Item::MonthLong => "%B",
                Item::MonthShort => "%b",
                Item::Ordinal => "%j",
            };
            out.push_str(spec);
        }
        out
    }

    pub fn format(&self, dt: DateTime) -> String {
        let mut out = String::new();
        self.write(&mut out, dt);
        out
    }

    pub(crate) fn write(&self, out: &mut String, dt: DateTime) {
        let d = dt.date;
        // Writing to a String can't fail, so the fmt::Result is ignored.
        for item in &self.items {
            let _ = match item {
                Item::Literal(s) => {
                    out.push_str(s);
                    Ok(())
                }
                Item::Year => write!(out, "{:04}", d.year),
                Item::Year2 => write!(out, "{:02}", d.year.rem_euclid(100)),
                Item::Month => write!(out, "{:02}", d.month),
                Item::Day => write!(out, "{:02}", d.day),
                Item::DaySpace => write!(out, "{:>2}", d.day),
                Item::Hour24 => write!(out, "{:02}", dt.hour),
                Item::Hour12 => write!(out, "{:02}", (dt.hour + 11) % 12 + 1),
                Item::Minute => write!(out, "{:02}", dt.minute),
                Item::Second => write!(out, "{:02}", dt.second),
                Item::AmPm => {
                    out.push_str(if dt.hour < 12 { "AM" } else { "PM" });
                    Ok(())
                }
                Item::WeekdayLong => {
                    out.push_str(WEEKDAYS[d.weekday()]);
                    Ok(())
                }
                Item::WeekdayShort => {
                    out.push_str(&WEEKDAYS[d.weekday()][..3]);
                    Ok(())
                }
                Item::MonthLong => {
                    out.push_str(MONTHS[usize::from(d.month - 1)]);
                    Ok(())
                }
                Item::MonthShort => {
                    out.push_str(&MONTHS[usize::from(d.month - 1)][..3]);
                    Ok(())
                }
                Item::Ordinal => write!(out, "{:03}", d.ordinal()),
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(y: i32, m: u8, d: u8) -> Date {
        Date::new(y, m, d).unwrap()
    }

    fn fmt(f: &str, dt: DateTime) -> String {
        DateFormat::parse(f).unwrap().format(dt)
    }

    #[test]
    fn validates_dates() {
        assert!(Date::new(2024, 2, 29).is_some());
        assert!(Date::new(2023, 2, 29).is_none());
        assert!(Date::new(1900, 2, 29).is_none());
        assert!(Date::new(2000, 2, 29).is_some());
        assert!(Date::new(2026, 4, 31).is_none());
        assert!(Date::new(2026, 12, 31).is_some());
        assert!(Date::new(2026, 13, 1).is_none());
        assert!(Date::new(2026, 0, 1).is_none());
        assert!(Date::new(2026, 1, 0).is_none());
    }

    #[test]
    fn validates_times() {
        let d = date(2026, 1, 1);
        assert!(DateTime::new(d, 23, 59, 59).is_some());
        assert!(DateTime::new(d, 24, 0, 0).is_none());
        assert!(DateTime::new(d, 0, 60, 0).is_none());
        assert!(DateTime::new(d, 0, 0, 60).is_none());
    }

    #[test]
    fn weekdays() {
        assert_eq!(date(1970, 1, 1).weekday(), 3); // Thursday
        assert_eq!(date(2026, 12, 21).weekday(), 0); // Monday
        assert_eq!(date(2000, 2, 29).weekday(), 1); // Tuesday
        assert_eq!(date(1600, 3, 1).weekday(), 2); // Wednesday
    }

    #[test]
    fn ordinals() {
        assert_eq!(date(2026, 1, 1).ordinal(), 1);
        assert_eq!(date(2026, 12, 31).ordinal(), 365);
        assert_eq!(date(2024, 12, 31).ordinal(), 366);
        assert_eq!(date(2024, 3, 1).ordinal(), 61);
    }

    #[test]
    fn formats_every_specifier() {
        let dt = DateTime::new(date(2026, 3, 5), 14, 7, 9).unwrap();
        assert_eq!(fmt("%Y-%m-%d %H:%M:%S", dt), "2026-03-05 14:07:09");
        assert_eq!(fmt("%y|%e|%I %p|%j", dt), "26| 5|02 PM|064");
        assert_eq!(fmt("%A %a %B %b", dt), "Thursday Thu March Mar");
        assert_eq!(fmt("100%% on %d/%m", dt), "100% on 05/03");
        assert_eq!(fmt("", dt), "");
        assert_eq!(fmt("plain æøå", dt), "plain æøå");
    }

    #[test]
    fn twelve_hour_clock_edges() {
        let d = date(2026, 1, 1);
        let at = |h| DateTime::new(d, h, 0, 0).unwrap();
        assert_eq!(fmt("%I %p", at(0)), "12 AM");
        assert_eq!(fmt("%I %p", at(1)), "01 AM");
        assert_eq!(fmt("%I %p", at(11)), "11 AM");
        assert_eq!(fmt("%I %p", at(12)), "12 PM");
        assert_eq!(fmt("%I %p", at(23)), "11 PM");
    }

    #[test]
    fn adds_days() {
        assert_eq!(date(2026, 12, 31).add_days(1), Some(date(2027, 1, 1)));
        assert_eq!(date(2024, 2, 28).add_days(1), Some(date(2024, 2, 29)));
        assert_eq!(date(2023, 2, 28).add_days(1), Some(date(2023, 3, 1)));
        assert_eq!(date(2026, 3, 1).add_days(-1), Some(date(2026, 2, 28)));
        assert_eq!(date(2026, 12, 21).add_days(0), Some(date(2026, 12, 21)));
        assert_eq!(date(2026, 12, 21).add_days(-365), Some(date(2025, 12, 21)));
        assert_eq!(date(1970, 1, 1).add_days(-1), Some(date(1969, 12, 31)));
        assert_eq!(date(2026, 1, 1).add_days(i64::MAX), None);
        for d in [date(1600, 3, 1), date(1999, 12, 31), date(2400, 2, 29)] {
            assert_eq!(Date::from_days_since_epoch(d.days_since_epoch()), Some(d));
        }
    }

    #[test]
    fn parses_iso() {
        assert_eq!(Date::parse_iso("2026-12-21"), Some(date(2026, 12, 21)));
        assert_eq!(Date::parse_iso(" 2026-1-5 "), Some(date(2026, 1, 5)));
        assert_eq!(Date::parse_iso("2026-02-30"), None);
        assert_eq!(Date::parse_iso("26-01-05"), None);
        assert_eq!(Date::parse_iso("2026-01"), None);
        assert_eq!(Date::parse_iso("2026-01-05-1"), None);
        assert_eq!(Date::parse_iso("2026-+1-05"), None);
        assert_eq!(Date::parse_iso("2026-001-05"), None);
        assert_eq!(Date::parse_iso(""), None);
        assert_eq!(date(2026, 1, 5).to_string(), "2026-01-05");
    }

    #[test]
    fn format_source_round_trips() {
        for src in [
            "%Y-%m-%d",
            "%A %e %B",
            "100%% %I:%M %p",
            "",
            "plain æøå",
            "%j%y%b%a%S%H",
        ] {
            let f = DateFormat::parse(src).unwrap();
            assert_eq!(f.to_source(), src);
            assert_eq!(DateFormat::parse(&f.to_source()), Ok(f));
        }
        assert_eq!(DateFormat::default_date().to_source(), "%Y-%m-%d");
        assert_eq!(DateFormat::default_time().to_source(), "%H:%M");
    }

    #[test]
    fn rejects_bad_specifiers() {
        assert_eq!(DateFormat::parse("%Q"), Err("%Q".to_owned()));
        assert_eq!(DateFormat::parse("%Y-%"), Err("%".to_owned()));
        assert_eq!(DateFormat::parse("%ø"), Err("%ø".to_owned()));
    }
}
