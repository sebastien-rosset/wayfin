//! Local time as a client reads it (SPEC-0155). Every instant stays in UTC; a zone is applied only
//! to what a person reads.

use std::fmt;

use geodesy::Position;

use crate::{When, WhenError, Zone};

/// The value of the setting `display.time_zone`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ZoneChoice {
    /// The zone of the computer the engine runs on.
    #[default]
    Computer,
    /// UTC.
    Utc,
    /// The zone of the last point of the active course.
    Arrival,
    /// The zone of the own position.
    Position,
    /// The offset of `display.time_offset`.
    Fixed,
}

/// Which rule gave the zone that is shown: the choice, or what stands in when it cannot be known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoneRule {
    /// The computer's zone.
    Computer,
    /// UTC: chosen, or the computer's zone cannot be known.
    Utc,
    /// The zone of where the course ends.
    Arrival,
    /// The zone of the own position now.
    Position,
    /// The zone of the last known position.
    LastPosition,
    /// The fixed offset.
    Fixed,
}

/// The zone screens show times in, now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayZone {
    /// What the setting says.
    pub choice: ZoneChoice,
    /// What gave the zone.
    pub rule: ZoneRule,
    /// The name of the zone, where the rule is one of a named zone.
    pub zone: Option<String>,
    /// Seconds ahead of UTC now; `None` for a named zone while the date is unknown.
    pub offset: Option<i32>,
    /// The local time now, as milliseconds since 1970 of a clock showing it; `None` while the
    /// date is unknown.
    pub local_millis: Option<i64>,
}

/// The time at a place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalTime {
    /// The name of the zone there; for a fixed offset, its label.
    pub zone: String,
    /// Seconds ahead of UTC at the instant.
    pub offset: i32,
    /// The local time, as milliseconds since 1970 of a clock showing it.
    pub local_millis: i64,
}

/// Why there is no local time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalTimeError {
    /// No calendar has the instant.
    OutOfRange,
}

impl fmt::Display for LocalTimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the instant is out of range")
    }
}

impl std::error::Error for LocalTimeError {}

/// Where the time zone file in use came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoneFileOrigin {
    /// Built into the program.
    BuiltIn,
    /// The data directory.
    DataDirectory,
}

/// The time zone file in use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneFileStatus {
    /// The release of the IANA time zone database.
    pub rules_release: String,
    /// The release of the zone map.
    pub map_release: String,
    /// When the file was made, in seconds since 1970.
    pub made: u64,
    /// Where it came from.
    pub origin: ZoneFileOrigin,
    /// What is wrong with a file of the data directory that is not used.
    pub problem: Option<String>,
}

/// Local time, as the engine gives it.
pub trait LocalTimes {
    /// The zone screens show times in, now.
    fn display_zone(&self) -> DisplayZone;

    /// The local time at a position at an instant (milliseconds since 1970 UTC).
    ///
    /// # Errors
    ///
    /// When no calendar has the instant.
    fn local_time(&self, position: Position, unix_millis: i64)
    -> Result<LocalTime, LocalTimeError>;

    /// The instant a time means, in milliseconds since 1970 UTC (SPEC-0293).
    ///
    /// # Errors
    ///
    /// When it means none, or two: see [`WhenError`].
    fn instant(&self, when: &When) -> Result<i64, WhenError>;

    /// The local time of a zone at an instant (milliseconds since 1970 UTC).
    ///
    /// # Errors
    ///
    /// When there is no such zone or offset, or no calendar has the instant.
    fn time_in(&self, zone: &Zone, unix_millis: i64) -> Result<LocalTime, WhenError>;

    /// The engine's date now, in milliseconds since 1970 UTC (SPEC-0153); `None` while it is
    /// unknown.
    fn now(&self) -> Option<i64>;

    /// The time zone file in use.
    fn zone_file(&self) -> ZoneFileStatus;
}

/// What an update of the time zone file did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Updated {
    /// The published file is the one in use: nothing was written.
    UpToDate,
    /// The published file was taken, and is in use.
    Replaced(ZoneFileStatus),
}

/// Why the time zone file was not updated. The file in use and the data directory are unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateError {
    /// The published file could not be fetched, and why.
    Fetch(String),
    /// What came is not a whole time zone file of this format, and why.
    Refused(String),
    /// The published file was made before the one in use.
    Older,
    /// The file could not be saved, and why.
    NotSaved(String),
}

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fetch(why) => write!(f, "the time zone file could not be fetched: {why}"),
            Self::Refused(why) => write!(f, "what was fetched is refused: {why}"),
            Self::Older => f.write_str("the published time zone file is older than the one in use"),
            Self::NotSaved(why) => write!(f, "the time zone file could not be saved: {why}"),
        }
    }
}

impl std::error::Error for UpdateError {}

/// Fetching a newer time zone file: an operation of the **change** group (ADR-0003). Nothing is
/// fetched unless it is asked.
pub trait ZoneUpdate {
    /// Fetches the published file, checks it whole, saves it in the data directory and uses it.
    ///
    /// # Errors
    ///
    /// See [`UpdateError`].
    fn update_zone_file(&self) -> Result<Updated, UpdateError>;
}

/// An offset as it is shown beside a time: `UTC`, `UTC+2`, `UTC-6`, `UTC+5:45`. Seconds, which
/// only old local mean times have, are not shown.
#[must_use]
pub fn offset_label(seconds: i32) -> String {
    let minutes = seconds.unsigned_abs() / 60;
    if minutes == 0 {
        return "UTC".to_owned();
    }
    let sign = if seconds < 0 { '-' } else { '+' };
    let (hours, rest) = (minutes / 60, minutes % 60);
    if rest == 0 {
        format!("UTC{sign}{hours}")
    } else {
        format!("UTC{sign}{hours}:{rest:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::offset_label;

    #[test]
    fn an_offset_is_labelled_without_an_abbreviation() {
        assert_eq!(offset_label(0), "UTC");
        assert_eq!(offset_label(7200), "UTC+2");
        assert_eq!(offset_label(-21_600), "UTC-6");
        assert_eq!(offset_label(20_700), "UTC+5:45");
        assert_eq!(offset_label(-34_200), "UTC-9:30");
    }
}
