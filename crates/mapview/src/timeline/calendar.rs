//! Times as a person reads them. `offset` is the seconds the zone is ahead of UTC.

use super::{DAY, HOUR};

const MINUTE: i64 = 60_000;
const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
pub(super) const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// The year, month (1 to 12) and day of the month of a day counted from 1970-01-01, in the
/// Gregorian calendar (H. Hinnant, "chrono-Compatible Low-Level Date Algorithms").
pub(super) fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    (year_of_era + era * 400 + i64::from(month <= 2), month, day)
}

/// The day, counted from 1970-01-01, of the first of a month.
pub(super) fn first_of(year: i64, month: i64) -> i64 {
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let shifted = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * shifted + 2) / 5;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// What a clock of the zone shows, counted like a UTC time.
fn local(millis: i64, offset: i32) -> i64 {
    millis.saturating_add(i64::from(offset) * 1000)
}

/// The hour and minute, as `14:32`.
#[must_use]
pub fn clock(millis: i64, offset: i32) -> String {
    let of_day = local(millis, offset).rem_euclid(DAY);
    format!("{:02}:{:02}", of_day / HOUR, of_day % HOUR / MINUTE)
}

/// The day, as `Fri 1 Jan`.
#[must_use]
pub fn date(millis: i64, offset: i32) -> String {
    let days = local(millis, offset).div_euclid(DAY);
    let (_, month, day) = civil(days);
    // 1970-01-01 was a Thursday.
    let weekday = usize::try_from((days.rem_euclid(7) + 4) % 7).unwrap_or(0);
    let month = usize::try_from(month - 1).unwrap_or(0);
    format!("{} {day} {}", WEEKDAYS[weekday], MONTHS[month])
}

/// How far `view` is from `now`, as `+1 d 0 h`, `+2 h 05 min` or `-45 min`.
#[must_use]
pub fn distance(view: i64, now: i64) -> String {
    let minutes = (view.saturating_sub(now).saturating_abs() + MINUTE / 2) / MINUTE;
    let (days, hours, minutes) = (minutes / 1440, minutes % 1440 / 60, minutes % 60);
    let sign = if view < now { '-' } else { '+' };
    if days > 0 {
        format!("{sign}{days} d {hours} h")
    } else if hours > 0 {
        format!("{sign}{hours} h {minutes:02} min")
    } else {
        format!("{sign}{minutes} min")
    }
}
