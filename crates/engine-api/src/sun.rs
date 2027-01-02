//! How light it is at a place, and when that changes: dawn, sunrise, sunset and dusk (SPEC-0304).
//! Times are milliseconds since 1970 UTC.

use std::fmt;

use crate::{Position, TimeRefused, When};

/// A change of the light. Each dawn and dusk is the sun's centre passing a depth below the horizon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SunEventKind {
    /// The sun rises past 18° below the horizon: the sky starts to lighten.
    AstronomicalDawn,
    /// It rises past 12° below: the sea horizon starts to show.
    NauticalDawn,
    /// It rises past 6° below.
    CivilDawn,
    /// The sun rises past 0.833° below the horizon, as almanacs count it.
    Sunrise,
    /// The sun sets past the same height.
    Sunset,
    /// It sets past 6° below.
    CivilDusk,
    /// It sets past 12° below: the sea horizon is lost.
    NauticalDusk,
    /// It sets past 18° below: the sky is as dark as it gets.
    AstronomicalDusk,
}

/// How light it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Daylight {
    /// The sun is up: from sunrise to sunset.
    Day,
    /// The sun is down, 6° below the horizon at most.
    CivilTwilight,
    /// The sun is between 6° and 12° below.
    NauticalTwilight,
    /// The sun is between 12° and 18° below.
    AstronomicalTwilight,
    /// The sun is more than 18° below.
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
    /// In order of time. A high latitude has days with none, or only some, of the eight.
    pub events: Vec<SunEvent>,
}

/// The part of the world that is at least as dark as `inside`.
#[derive(Debug, Clone, PartialEq)]
pub struct LightArea {
    /// The lightest it is inside the area.
    pub inside: Daylight,
    /// Closed rings; none crosses the 180° meridian. Inside is inside an odd number of them.
    pub rings: Vec<Vec<Position>>,
    /// The boundary where the sun is going down.
    pub dusk: Vec<Vec<Position>>,
    /// The boundary where the sun is coming up.
    pub dawn: Vec<Vec<Position>>,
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

    /// The areas of the world darker than day at an instant, the lightest first (SPEC-0316).
    ///
    /// # Errors
    ///
    /// A time that names no instant.
    fn light_areas(&self, when: &When) -> Result<Vec<LightArea>, SunError>;
}
