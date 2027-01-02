//! Where the clock changes: over an area, at a place and along a route (SPEC-0317).

use std::fmt;

use crate::{Area, Position, TimeRefused, When};

/// The label of one part of a map with one offset.
#[derive(Debug, Clone, PartialEq)]
pub struct ZoneLabel {
    /// A place inside the part.
    pub at: Position,
    /// The zone at that place.
    pub zone: String,
    /// Seconds ahead of UTC.
    pub offset: i32,
    /// Whether it is a nautical zone of the open sea.
    pub sea: bool,
}

/// The time zones of an area at an instant.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ZoneMap {
    /// Lines across which the offset differs. None crosses the 180° meridian.
    pub lines: Vec<Vec<Position>>,
    /// The nautical zones: the rings of each polygon, whose inside is the places inside an odd
    /// number of them.
    pub sea: Vec<Vec<Vec<Position>>>,
    /// One label for each part with one offset that is large enough.
    pub labels: Vec<ZoneLabel>,
    /// Whom the zone map is from and under which licence.
    pub credit: String,
}

/// The next time the clocks of a place change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoneChange {
    /// When, ms since 1970 UTC.
    pub time: i64,
    /// Seconds ahead of UTC until then.
    pub before: i32,
    /// Seconds ahead of UTC from then.
    pub after: i32,
}

/// Where a route enters a country's waters with another offset.
#[derive(Debug, Clone, PartialEq)]
pub struct ZoneCrossing {
    /// Where.
    pub at: Position,
    /// When the boat is there, ms since 1970 UTC.
    pub time: i64,
    /// The zone entered.
    pub zone: String,
    /// The offset of the last country's zone, or of the departure, in seconds.
    pub before: i32,
    /// The offset of the zone entered, in seconds.
    pub after: i32,
}

/// Why there is no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZoneMapError {
    /// A time of the request names no instant (SPEC-0293).
    Time(TimeRefused),
    /// It is not something that can be asked for.
    BadRequest(String),
}

impl fmt::Display for ZoneMapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Time(why) => why.fmt(f),
            Self::BadRequest(why) => write!(f, "not done: {why}"),
        }
    }
}

impl std::error::Error for ZoneMapError {}

/// The time zones as a map.
pub trait ZoneMaps {
    /// The time zones of an area at an instant.
    ///
    /// # Errors
    ///
    /// A time that names no instant, or an area that is none.
    fn zone_map(&self, area: &Area, when: &When) -> Result<ZoneMap, ZoneMapError>;

    /// The time zones of a turned rectangle at an instant: its four corners in order, as it is on
    /// a Mercator map. Labels are within it; lines and nautical zones are those of the box around
    /// it (SPEC-0360).
    ///
    /// # Errors
    ///
    /// A time that names no instant, or corners that are no convex shape.
    fn zone_map_within(
        &self,
        corners: &[Position; 4],
        when: &When,
    ) -> Result<ZoneMap, ZoneMapError>;

    /// The next change of the offset at a place after an instant; none where it does not change.
    ///
    /// # Errors
    ///
    /// A time that names no instant.
    fn next_zone_change(
        &self,
        position: Position,
        when: &When,
    ) -> Result<Option<ZoneChange>, ZoneMapError>;

    /// Where a route sailed at `speed` metres a second enters a country's waters with another
    /// offset.
    ///
    /// # Errors
    ///
    /// A time that names no instant, fewer than two positions or a speed that is not above zero.
    fn zone_crossings(
        &self,
        route: &[Position],
        departure: &When,
        speed: f64,
    ) -> Result<Vec<ZoneCrossing>, ZoneMapError>;
}
