//! Civil-date arithmetic implemented from scratch (no `chrono`).
//!
//! Dates are represented internally as a count of days since 1970-01-01
//! (the Unix epoch day). Conversion between a `(year, month, day)` triple
//! and that day count uses Howard Hinnant's well-known
//! `days_from_civil` / `civil_from_days` algorithms, which are exact for
//! the proleptic Gregorian calendar over a very wide year range.

use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

/// A calendar date, stored as days since 1970-01-01.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    /// Days since 1970-01-01 (negative for earlier dates).
    pub days: i64,
}

/// Day of the week. `Sunday` is index 0 to match common conventions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weekday {
    Sunday,
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
}

impl Weekday {
    /// Arabic name of the weekday.
    pub fn arabic_name(self) -> &'static str {
        match self {
            Weekday::Sunday => "الأحد",
            Weekday::Monday => "الاثنين",
            Weekday::Tuesday => "الثلاثاء",
            Weekday::Wednesday => "الأربعاء",
            Weekday::Thursday => "الخميس",
            Weekday::Friday => "الجمعة",
            Weekday::Saturday => "السبت",
        }
    }

    /// English name of the weekday.
    pub fn english_name(self) -> &'static str {
        match self {
            Weekday::Sunday => "Sunday",
            Weekday::Monday => "Monday",
            Weekday::Tuesday => "Tuesday",
            Weekday::Wednesday => "Wednesday",
            Weekday::Thursday => "Thursday",
            Weekday::Friday => "Friday",
            Weekday::Saturday => "Saturday",
        }
    }
}

/// Returns `true` when `year` is a leap year in the Gregorian calendar.
pub fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// Number of days in `month` (1..=12) of `year`. Returns 0 for bad months.
pub fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Howard Hinnant's `days_from_civil`: days since 1970-01-01.
///
/// The algorithm shifts the year to start in March so that the leap day
/// falls at the end of the shifted year, which makes the arithmetic
/// branch-free and exact.
pub fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400; // year of era, [0, 399]
    let mp = ((month + 9) % 12) as i64; // shifted month, Mar=0 .. Feb=11
    let doy = (153 * mp + 2) / 5 + day as i64 - 1; // day of shifted year
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy; // day of era
    era * 146_097 + doe - 719_468 // 719468 = days from 0000-03-01 to epoch
}

/// Inverse of [`days_from_civil`]: returns `(year, month, day)`.
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // shifted month, Mar=0 .. Feb=11
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = if month <= 2 { y + 1 } else { y };
    (year, month, day)
}

impl Date {
    /// Builds a date from a civil triple, validating every component.
    pub fn from_ymd(year: i64, month: u32, day: u32) -> Result<Date, String> {
        if !(1..=12).contains(&month) {
            return Err(format!("شهر غير صالح / invalid month: {month}"));
        }
        let max_day = days_in_month(year, month);
        if day == 0 || day > max_day {
            return Err(format!(
                "يوم غير صالح / invalid day: {day} (الحد الأقصى / max {max_day})"
            ));
        }
        Ok(Date {
            days: days_from_civil(year, month, day),
        })
    }

    /// Wraps a raw day count.
    pub fn from_days(days: i64) -> Date {
        Date { days }
    }

    /// Today's date in UTC, derived from the system clock.
    ///
    /// Note: this is the UTC calendar day. For a student in Sudan
    /// (UTC+2) the date may roll over up to two hours after local
    /// midnight; that is an acceptable trade-off for a study log and
    /// is documented in the README.
    pub fn today() -> Date {
        match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(elapsed) => Date {
                days: (elapsed.as_secs() / 86_400) as i64,
            },
            Err(err) => Date {
                // Clock set before 1970: count backwards.
                days: -((err.duration().as_secs() / 86_400) as i64) - 1,
            },
        }
    }

    /// Parses `YYYY-MM-DD` (single-digit month/day are also accepted).
    pub fn parse(text: &str) -> Result<Date, String> {
        let trimmed = text.trim();
        let parts: Vec<&str> = trimmed.split('-').collect();
        if parts.len() != 3 {
            return Err(format!(
                "صيغة تاريخ غير صحيحة / bad date format: '{text}' (استخدم / use YYYY-MM-DD)"
            ));
        }
        let year: i64 = parts[0]
            .parse()
            .map_err(|_| format!("سنة غير صالحة / invalid year in '{text}'"))?;
        let month: u32 = parts[1]
            .parse()
            .map_err(|_| format!("شهر غير صالح / invalid month in '{text}'"))?;
        let day: u32 = parts[2]
            .parse()
            .map_err(|_| format!("يوم غير صالح / invalid day in '{text}'"))?;
        Date::from_ymd(year, month, day)
    }

    /// `(year, month, day)` triple for this date.
    pub fn ymd(self) -> (i64, u32, u32) {
        civil_from_days(self.days)
    }

    /// The date `n` days after this one (negative `n` moves backwards).
    pub fn add_days(self, n: i64) -> Date {
        Date {
            days: self.days + n,
        }
    }

    /// Signed number of days from `self` until `other`
    /// (positive when `other` is in the future).
    pub fn days_until(self, other: Date) -> i64 {
        other.days - self.days
    }

    /// Day of the week. 1970-01-01 was a Thursday.
    pub fn weekday(self) -> Weekday {
        match self.days.rem_euclid(7) {
            0 => Weekday::Thursday,
            1 => Weekday::Friday,
            2 => Weekday::Saturday,
            3 => Weekday::Sunday,
            4 => Weekday::Monday,
            5 => Weekday::Tuesday,
            _ => Weekday::Wednesday,
        }
    }

    /// `true` when this date is strictly before `other`.
    pub fn is_before(self, other: Date) -> bool {
        self.days < other.days
    }

    /// `true` when this date is today or earlier (i.e. something due
    /// on this date should be done now).
    pub fn is_due(self, today: Date) -> bool {
        self.days <= today.days
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (year, month, day) = self.ymd();
        write!(f, "{year:04}-{month:02}-{day:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_is_day_zero() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(civil_from_days(0), (1970, 1, 1));
    }

    #[test]
    fn known_dates() {
        // 2000-01-01 is day 10957; 2026-12-26 is day 20813.
        assert_eq!(days_from_civil(2000, 1, 1), 10_957);
        assert_eq!(days_from_civil(2026, 12, 26), 20_813);
        assert_eq!(civil_from_days(20_813), (2026, 12, 26));
        // Unix timestamp 1_700_000_000 fell on 2023-11-14.
        assert_eq!(days_from_civil(2023, 11, 14), 1_700_000_000 / 86_400);
    }

    #[test]
    fn round_trip_over_wide_range() {
        let mut day = -200_000;
        while day < 200_000 {
            let (y, m, d) = civil_from_days(day);
            assert_eq!(days_from_civil(y, m, d), day, "failed at {y}-{m}-{d}");
            day += 37; // stride hits varied months/leap cases
        }
    }

    #[test]
    fn leap_year_rules() {
        assert!(is_leap_year(2024));
        assert!(!is_leap_year(2023));
        assert!(!is_leap_year(1900)); // divisible by 100, not by 400
        assert!(is_leap_year(2000)); // divisible by 400
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2023, 2), 28);
        assert_eq!(days_in_month(2026, 4), 30);
        assert_eq!(days_in_month(2026, 13), 0);
    }

    #[test]
    fn parse_and_format() {
        let d = Date::parse("2026-12-26").unwrap();
        assert_eq!(d.to_string(), "2026-12-26");
        assert_eq!(Date::parse("2026-1-5").unwrap().to_string(), "2026-01-05");
        assert!(Date::parse("26/12/2026").is_err());
        assert!(Date::parse("2026-13-01").is_err());
        assert!(Date::parse("2023-02-29").is_err()); // not a leap year
        assert!(Date::parse("2024-02-29").is_ok());
        assert!(Date::parse("hello").is_err());
        assert!(Date::parse("").is_err());
    }

    #[test]
    fn weekday_known_values() {
        // 1970-01-01 Thursday, 2026-12-26 Saturday, 2000-01-01 Saturday.
        assert_eq!(Date::from_days(0).weekday(), Weekday::Thursday);
        assert_eq!(
            Date::parse("2026-12-26").unwrap().weekday(),
            Weekday::Saturday
        );
        assert_eq!(
            Date::parse("2000-01-01").unwrap().weekday(),
            Weekday::Saturday
        );
        assert_eq!(
            Date::parse("2024-02-29").unwrap().weekday(),
            Weekday::Thursday
        );
    }

    #[test]
    fn arithmetic() {
        let a = Date::parse("2026-12-31").unwrap();
        assert_eq!(a.add_days(1).to_string(), "2027-01-01");
        assert_eq!(a.add_days(-31).to_string(), "2026-11-30");
        let b = Date::parse("2027-01-15").unwrap();
        assert_eq!(a.days_until(b), 15);
        assert_eq!(b.days_until(a), -15);
        assert!(a.is_before(b));
        assert!(a.is_due(a));
        assert!(!b.is_due(a));
    }

    #[test]
    fn today_is_sane() {
        let today = Date::today();
        // Any plausible run date for this program.
        assert!(today.days > days_from_civil(2020, 1, 1));
        assert!(today.days < days_from_civil(2100, 1, 1));
    }
}
