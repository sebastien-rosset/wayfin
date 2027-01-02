//! A time as a client gives it (SPEC-0293): now, a UTC instant, or a date and time of a zone. This
//! crate has no zone rules: the engine resolves one to the instant it means.

use std::fmt;
use std::str::FromStr;

use geodesy::Position;

use crate::{offset_label, utc_millis, utc_text};

/// The offsets that a client may give, in seconds ahead of UTC.
pub const OFFSETS: std::ops::RangeInclusive<i32> = -12 * 3600..=14 * 3600;

/// A time as a client gives it. Instants are milliseconds since 1970-01-01 UTC.
#[derive(Debug, Clone, PartialEq)]
pub enum When {
    /// The engine's date when the request is made.
    Now,
    /// So many milliseconds after the engine's date when the request is made, or before it when
    /// negative.
    FromNow(i64),
    /// An instant.
    Utc(i64),
    /// A date and time of day of a zone.
    Local {
        /// What a clock of the zone shows, as milliseconds since 1970 of that clock.
        clock: i64,
        /// Which clock is meant.
        zone: Zone,
    },
}

/// Whose clock a local time is of.
#[derive(Debug, Clone, PartialEq)]
pub enum Zone {
    /// A zone by name, such as `Europe/Paris`, with its daylight saving.
    Named(String),
    /// A fixed offset, in seconds ahead of UTC.
    Offset(i32),
    /// A zone by name, and the offset that says which of two readings is meant.
    NamedOffset {
        /// The zone.
        name: String,
        /// Seconds ahead of UTC.
        offset: i32,
    },
    /// The zone at a position.
    At(Position),
    /// That of the setting `display.time_zone`.
    Display,
}

/// An instant and how far the clock that shows it is ahead of UTC then.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoneReading {
    /// Milliseconds since 1970 UTC.
    pub at: i64,
    /// Seconds ahead of UTC.
    pub offset: i32,
}

/// A time of a request that names no instant: which one, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeRefused {
    /// Which time of the request, such as `from` or `time 3`.
    pub what: String,
    /// Why.
    pub why: WhenError,
}

impl fmt::Display for TimeRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.what, self.why)
    }
}

impl std::error::Error for TimeRefused {}

/// Why a time names no instant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WhenError {
    /// The time zone file or the settings that resolving needs cannot be read, and why.
    Unavailable(String),
    /// It is now that was asked, and the engine has no date.
    UnknownDate,
    /// The time zone file has no zone of this name.
    UnknownZone(String),
    /// The offset is not within [`OFFSETS`].
    Offset,
    /// No calendar of four-digit years has the instant.
    OutOfRange,
    /// The zone does not have that offset at that time.
    WrongOffset,
    /// The clock goes forward past this time and never shows it.
    Skipped {
        /// An instant before the change, whose clock shows the time less what is skipped.
        before: ZoneReading,
        /// An instant after the change, whose clock shows the time plus what is skipped.
        after: ZoneReading,
    },
    /// The clock goes back and shows this time twice.
    Repeated {
        /// The first time it is shown.
        earlier: ZoneReading,
        /// The second.
        later: ZoneReading,
    },
}

impl fmt::Display for WhenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let reading = |r: &ZoneReading| format!("{} ({})", utc_text(r.at), offset_label(r.offset));
        match self {
            Self::Unavailable(why) => write!(f, "local time cannot be worked out: {why}"),
            Self::UnknownDate => f.write_str("the date is not known"),
            Self::UnknownZone(name) => write!(f, "there is no time zone {name}"),
            Self::Offset => f.write_str("an offset is from -12:00 to +14:00"),
            Self::OutOfRange => f.write_str("the time is out of range"),
            Self::WrongOffset => f.write_str("the zone does not have that offset then"),
            Self::Skipped { before, after } => write!(
                f,
                "the clock skips that time: give {} or {}",
                reading(before),
                reading(after)
            ),
            Self::Repeated { earlier, later } => write!(
                f,
                "the clock shows that time twice, at {} and {}: give its offset too",
                reading(earlier),
                reading(later)
            ),
        }
    }
}

impl std::error::Error for WhenError {}

/// Why a text is not a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhenTextError {
    /// It has none of the forms.
    Form,
    /// A date with no time of day.
    NoTime,
    /// Neither `Z`, an offset nor a zone in brackets.
    NoZone,
    /// A date or time that there is not.
    NoSuchDate,
    /// An offset that no clock has.
    Offset,
    /// A position out of range.
    Position,
}

impl fmt::Display for WhenTextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Form => {
                "a time is `now`, `now+2:30`, `2027-06-01T21:00Z`, or a local date and time with an offset \
                 or a zone, such as `2027-06-01T14:00[America/Los_Angeles]`"
            }
            Self::NoTime => "a time of day is needed with the date",
            Self::NoZone => "the zone is not said: add `Z`, an offset or a zone in brackets",
            Self::NoSuchDate => "there is no such date and time",
            Self::Offset => "an offset is from -12:00 to +14:00",
            Self::Position => "a position is `[@LATITUDE,LONGITUDE]`",
        })
    }
}

impl std::error::Error for WhenTextError {}

/// Whether `text` is shaped like `pattern`, in which `9` is any digit.
fn shaped(text: &str, pattern: &str) -> bool {
    text.len() == pattern.len()
        && text.bytes().zip(pattern.bytes()).all(|(t, p)| match p {
            b'9' => t.is_ascii_digit(),
            _ => t == p,
        })
}

/// `+HH:MM` or `-HH:MM` as seconds.
fn offset(text: &str) -> Result<i32, WhenTextError> {
    let (sign, rest) = match text.split_at_checked(1) {
        Some(("+", rest)) => (1, rest),
        Some(("-", rest)) => (-1, rest),
        _ => return Err(WhenTextError::Form),
    };
    if !shaped(rest, "99:99") {
        return Err(WhenTextError::Form);
    }
    let part = |range| rest.get(range).and_then(|t: &str| t.parse::<i32>().ok());
    let (Some(hours), Some(minutes)) = (part(0..2), part(3..5)) else {
        return Err(WhenTextError::Form);
    };
    let seconds = sign * (hours * 3600 + minutes * 60);
    (minutes < 60 && OFFSETS.contains(&seconds))
        .then_some(seconds)
        .ok_or(WhenTextError::Offset)
}

/// `+H:MM` or `-H:MM` of up to four digits of hours, as milliseconds.
fn from_now(text: &str) -> Result<i64, WhenTextError> {
    let (sign, rest) = match text.split_at_checked(1) {
        Some(("+", rest)) => (1, rest),
        Some(("-", rest)) => (-1, rest),
        _ => return Err(WhenTextError::Form),
    };
    let (hours, minutes) = rest.split_once(':').ok_or(WhenTextError::Form)?;
    let digits = |t: &str| t.bytes().all(|b| b.is_ascii_digit());
    if !(1..=4).contains(&hours.len()) || minutes.len() != 2 || !digits(hours) || !digits(minutes) {
        return Err(WhenTextError::Form);
    }
    let (Ok(hours), Ok(minutes)) = (hours.parse::<i64>(), minutes.parse::<i64>()) else {
        return Err(WhenTextError::Form);
    };
    if minutes >= 60 {
        return Err(WhenTextError::Form);
    }
    Ok(sign * (hours * 60 + minutes) * 60_000)
}

/// What is in the brackets.
fn zone(text: &str) -> Result<Zone, WhenTextError> {
    if text == "display" {
        return Ok(Zone::Display);
    }
    if let Some(place) = text.strip_prefix('@') {
        return place
            .split_once(',')
            .and_then(|(latitude, longitude)| {
                Position::from_degrees(latitude.parse().ok()?, longitude.parse().ok()?).ok()
            })
            .map(Zone::At)
            .ok_or(WhenTextError::Position);
    }
    let of_a_name = |b: u8| b.is_ascii_alphanumeric() || b"_-+/".contains(&b);
    (!text.is_empty() && text.bytes().all(of_a_name))
        .then(|| Zone::Named(text.to_owned()))
        .ok_or(WhenTextError::Form)
}

impl FromStr for When {
    type Err = WhenTextError;

    /// Reads the text form of SPEC-0293.
    fn from_str(text: &str) -> Result<Self, WhenTextError> {
        if text == "now" {
            return Ok(Self::Now);
        }
        if !text.is_ascii() {
            return Err(WhenTextError::Form);
        }
        if let Some(span) = text.strip_prefix("now") {
            return from_now(span).map(Self::FromNow);
        }
        let (head, bracket) = match text.strip_suffix(']') {
            Some(open) => {
                let (head, inner) = open.split_once('[').ok_or(WhenTextError::Form)?;
                (head, Some(inner))
            }
            None => (text, None),
        };
        let (date, rest) = head.split_at_checked(10).ok_or(WhenTextError::Form)?;
        if !shaped(date, "9999-99-99") {
            return Err(WhenTextError::Form);
        }
        let Some(rest) = rest.strip_prefix('T') else {
            let only_a_date = rest.is_empty() || rest == "Z" || offset(rest).is_ok();
            return Err(if only_a_date {
                WhenTextError::NoTime
            } else {
                WhenTextError::Form
            });
        };
        let end = rest.find(['Z', '+', '-']).unwrap_or(rest.len());
        let (time, suffix) = rest.split_at_checked(end).ok_or(WhenTextError::Form)?;
        let full = if shaped(time, "99:99") {
            format!("{date}T{time}:00Z")
        } else if shaped(time, "99:99:99") || shaped(time, "99:99:99.999") {
            format!("{date}T{time}Z")
        } else {
            return Err(WhenTextError::Form);
        };
        let clock = utc_millis(&full).ok_or(WhenTextError::NoSuchDate)?;
        let local = |zone| Ok(Self::Local { clock, zone });
        match (suffix, bracket.map(zone).transpose()?) {
            ("Z", None) => Ok(Self::Utc(clock)),
            ("Z", Some(_)) => Err(WhenTextError::Form),
            ("", None) => Err(WhenTextError::NoZone),
            ("", Some(zone)) => local(zone),
            (suffix, None) => local(Zone::Offset(offset(suffix)?)),
            (suffix, Some(Zone::Named(name))) => local(Zone::NamedOffset {
                name,
                offset: offset(suffix)?,
            }),
            (_, Some(_)) => Err(WhenTextError::Form),
        }
    }
}

#[cfg(test)]
mod tests;
