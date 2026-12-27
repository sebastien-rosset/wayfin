//! Time on the engine's clock, and how a date and time is written.

use std::time::Duration;

/// A point on a monotonic clock, in nanoseconds from an arbitrary start, the engine's own. What was
/// restored from before the engine started lies before it (SPEC-0166).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Monotonic(i64);

fn signed(nanos: u128) -> i64 {
    i64::try_from(nanos).unwrap_or(i64::MAX)
}

impl Monotonic {
    /// The start of the clock.
    pub const ZERO: Monotonic = Monotonic(0);

    /// The earliest instant: what to ask from for all that is known.
    pub const MIN: Monotonic = Monotonic(i64::MIN);

    /// An instant from nanoseconds after the start.
    pub const fn from_nanos(nanos: u64) -> Self {
        if nanos > i64::MAX as u64 {
            Self(i64::MAX)
        } else {
            Self(nanos as i64)
        }
    }

    /// An instant from milliseconds after the start, saturating at the largest instant.
    pub const fn from_millis(millis: u64) -> Self {
        Self::from_nanos(millis.saturating_mul(1_000_000))
    }

    /// An instant from whole seconds after the start, saturating at the largest instant.
    pub const fn from_secs(secs: u64) -> Self {
        Self::from_nanos(secs.saturating_mul(1_000_000_000))
    }

    /// Nanoseconds from the start of the clock; zero for an instant before it.
    pub const fn as_nanos(self) -> u64 {
        if self.0 < 0 { 0 } else { self.0 as u64 }
    }

    /// This instant plus a duration, saturating at the largest instant.
    pub fn plus(self, duration: Duration) -> Self {
        Self(self.0.saturating_add(signed(duration.as_nanos())))
    }

    /// This instant less a duration, which may lie before the start.
    pub fn minus(self, duration: Duration) -> Self {
        Self(self.0.saturating_sub(signed(duration.as_nanos())))
    }

    /// The time from `earlier` to this instant; zero if `earlier` is later.
    pub fn since(self, earlier: Monotonic) -> Duration {
        let nanos = i128::from(self.0) - i128::from(earlier.0);
        Duration::from_nanos(u64::try_from(nanos).unwrap_or(0))
    }
}

/// Milliseconds since 1970 as `2024-02-29T23:59:59.250Z`.
pub fn utc_text(milliseconds: i64) -> String {
    const DAY: i64 = 24 * 60 * 60 * 1000;
    let (days, rest) = (milliseconds.div_euclid(DAY), milliseconds.rem_euclid(DAY));
    // Days since 1 March of year 0, in eras of 400 years: a leap day is the last of its year.
    let shifted = days + 719_468;
    let (era, day) = (shifted.div_euclid(146_097), shifted.rem_euclid(146_097));
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = era * 400 + year + i64::from(month <= 2);
    let (minutes, milliseconds) = (rest / 60_000, rest % 60_000);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        minutes / 60,
        minutes % 60,
        milliseconds / 1000,
        milliseconds % 1000
    )
}

/// The milliseconds since 1970 of a UTC date and time written as `2024-02-29T23:59:59Z`, with or
/// without milliseconds; `None` for any other text, a date that there is not among them.
pub fn utc_millis(text: &str) -> Option<i64> {
    let whole = match text.len() {
        20 => format!("{}.000Z", text.strip_suffix('Z')?),
        24 => text.to_owned(),
        _ => return None,
    };
    let number = |from: usize, to: usize| -> Option<i64> {
        let digits = whole.get(from..to)?;
        digits
            .bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| digits.parse().ok())?
    };
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    let (hour, minute) = (number(11, 13)?, number(14, 16)?);
    let (second, rest) = (number(17, 19)?, number(20, 23)?);
    // The inverse of the days of `utc_text`.
    let year = year - i64::from(month <= 2);
    let (era, year) = (year.div_euclid(400), year.rem_euclid(400));
    let day = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = era * 146_097 + year * 365 + year / 4 - year / 100 + day - 719_468;
    let millis = (((days * 24 + hour) * 60 + minute) * 60 + second) * 1000 + rest;
    // Written again it is the same only if every field was in its range.
    (utc_text(millis) == whole).then_some(millis)
}
