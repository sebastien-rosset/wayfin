//! How light it is at a place, and when that changes: dawn, sunrise, sunset and dusk (SPEC-0304).
//! Times are milliseconds since 1970 UTC.

use std::fmt;

use crate::{Position, TimeRefused, When};

/// A change of the light.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SunEventKind {
    /// Civil dawn: the sun's centre rises past 6° below the horizon.
    Dawn,
    /// The sun rises past 0.833° below the horizon, as almanacs count it.
    Sunrise,
    /// The sun sets past the same height.
    Sunset,
    /// Civil dusk: the sun's centre sets past 6° below the horizon.
    Dusk,
}

/// How light it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Daylight {
    /// The sun is up: from sunrise to sunset.
    Day,
    /// Civil twilight: after dawn and before sunrise, or after sunset and before dusk.
    Twilight,
    /// The sun is more than 6° below the horizon.
    Night,
}

/// One change of the light.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SunEvent {
    /// When, ms since 1970 UTC.
    pub time: i64,
    /// What happens.
    pub kind: SunEventKind,
}

/// The light at a place from one instant to another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SunEvents {
    /// How light it is at the first instant.
    pub at_start: Daylight,
    /// In order of time. A high latitude has days with none, or only some, of the four.
    pub events: Vec<SunEvent>,
}

/// Why there is no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SunError {
    /// A time of the request names no instant (SPEC-0293).
    Time(TimeRefused),
    /// It is not something that can be asked for.
    BadRequest(String),
}

impl fmt::Display for SunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Time(why) => why.fmt(f),
            Self::BadRequest(why) => write!(f, "not done: {why}"),
        }
    }
}

impl std::error::Error for SunError {}

/// The light of the sun at any place, with no data and no connection (ADR-0003, the read group).
pub trait SunTimes {
    /// The light at `from` and the changes of it from `from` to `to`, both included.
    ///
    /// # Errors
    ///
    /// When a time names no instant, or the span is backwards or longer than 366 days.
    fn sun_events(&self, position: Position, from: &When, to: &When)
    -> Result<SunEvents, SunError>;
}
