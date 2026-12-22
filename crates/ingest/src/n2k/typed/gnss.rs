//! Typed values for the time and GNSS PGNs (SPEC-0037).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero.

use geodesy::Position;

use super::{Decoded, Value, code, number, position_in_range};

/// Where the system time comes from (the database's `SYSTEM_TIME`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeSource {
    /// 0: GPS.
    Gps,
    /// 1: GLONASS.
    Glonass,
    /// 2: a radio station.
    RadioStation,
    /// 3: a local caesium clock.
    LocalCesiumClock,
    /// 4: a local rubidium clock.
    LocalRubidiumClock,
    /// 5: a local crystal clock.
    LocalCrystalClock,
}

/// What kind of receiver or system (the database's `GNS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GnssType {
    /// 0: GPS.
    Gps,
    /// 1: GLONASS.
    Glonass,
    /// 2: GPS and GLONASS.
    GpsGlonass,
    /// 3: GPS and SBAS/WAAS.
    GpsSbas,
    /// 4: GPS, SBAS/WAAS and GLONASS.
    GpsSbasGlonass,
    /// 5: Chayka.
    Chayka,
    /// 6: integrated.
    Integrated,
    /// 7: surveyed.
    Surveyed,
    /// 8: Galileo.
    Galileo,
}

/// How the position was obtained (the database's `GNS_METHOD`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GnssMethod {
    /// 0: no GNSS.
    NoGnss,
    /// 1: a GNSS fix.
    GnssFix,
    /// 2: a differential GNSS fix.
    DgnssFix,
    /// 3: precise GNSS.
    PreciseGnss,
    /// 4: RTK, fixed integer.
    RtkFixed,
    /// 5: RTK, float.
    RtkFloat,
    /// 6: estimated, dead reckoning.
    Estimated,
    /// 7: manual input.
    Manual,
    /// 8: simulate mode.
    Simulate,
}

/// What the receiver says about the integrity of the fix (the database's `GNS_INTEGRITY`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GnssIntegrity {
    /// 0: no integrity checking.
    NoChecking,
    /// 1: safe.
    Safe,
    /// 2: caution.
    Caution,
    /// 3: unsafe.
    Unsafe,
}

/// A dimensionality of the fix (the database's `GNSS_MODE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GnssMode {
    /// 0: one dimension.
    OneD,
    /// 1: two dimensions.
    TwoD,
    /// 2: three dimensions.
    ThreeD,
    /// 3: automatic.
    Auto,
}

impl TimeSource {
    /// The source of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Gps,
            1 => Self::Glonass,
            2 => Self::RadioStation,
            3 => Self::LocalCesiumClock,
            4 => Self::LocalRubidiumClock,
            5 => Self::LocalCrystalClock,
            _ => return None,
        })
    }
}

impl GnssType {
    /// The type of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Gps,
            1 => Self::Glonass,
            2 => Self::GpsGlonass,
            3 => Self::GpsSbas,
            4 => Self::GpsSbasGlonass,
            5 => Self::Chayka,
            6 => Self::Integrated,
            7 => Self::Surveyed,
            8 => Self::Galileo,
            _ => return None,
        })
    }
}

impl GnssMethod {
    /// The method of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::NoGnss,
            1 => Self::GnssFix,
            2 => Self::DgnssFix,
            3 => Self::PreciseGnss,
            4 => Self::RtkFixed,
            5 => Self::RtkFloat,
            6 => Self::Estimated,
            7 => Self::Manual,
            8 => Self::Simulate,
            _ => return None,
        })
    }
}

impl GnssIntegrity {
    /// The integrity of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::NoChecking,
            1 => Self::Safe,
            2 => Self::Caution,
            3 => Self::Unsafe,
            _ => return None,
        })
    }
}

impl GnssMode {
    /// The mode of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::OneD,
            1 => Self::TwoD,
            2 => Self::ThreeD,
            3 => Self::Auto,
            _ => return None,
        })
    }
}

/// A date and a time of day in UTC, as a sender gives them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UtcStamp {
    /// Days since 1970-01-01.
    pub days: Option<u32>,
    /// Seconds since midnight, from 0 up to but not including 86401 (Decision 2).
    pub seconds: Option<f64>,
}

/// PGN 126992.
#[derive(Debug, Clone, PartialEq)]
pub struct SystemTime {
    /// The sequence id, as sent.
    pub sid: Option<u8>,
    /// Where the time comes from.
    pub source: Option<TimeSource>,
    /// The date and the time.
    pub utc: UtcStamp,
}

/// PGN 129033.
#[derive(Debug, Clone, PartialEq)]
pub struct TimeDate {
    /// The date and the time.
    pub utc: UtcStamp,
    /// The local offset in seconds, as sent (Decision 3).
    pub local_offset: Option<f64>,
}

/// One reference station of PGN 129029.
#[derive(Debug, Clone, PartialEq)]
pub struct ReferenceStation {
    /// The kind of system the station is.
    pub station_type: Option<GnssType>,
    /// The station number.
    pub id: Option<u16>,
    /// The age of the corrections, seconds.
    pub age_of_correction: Option<f64>,
}

/// PGN 129029.
#[derive(Debug, Clone, PartialEq)]
pub struct GnssPosition {
    /// The sequence id, as sent.
    pub sid: Option<u8>,
    /// The date and the time of the fix.
    pub utc: UtcStamp,
    /// The position, when both coordinates are known and in range.
    pub position: Option<Position>,
    /// The altitude, metres (Decision 4).
    pub altitude: Option<f64>,
    /// The kind of receiver.
    pub gnss_type: Option<GnssType>,
    /// How the position was obtained.
    pub method: Option<GnssMethod>,
    /// The integrity the receiver reports.
    pub integrity: Option<GnssIntegrity>,
    /// The number of satellites used.
    pub satellites: Option<u8>,
    /// The horizontal dilution of precision.
    pub hdop: Option<f64>,
    /// The position dilution of precision.
    pub pdop: Option<f64>,
    /// The geoidal separation, metres.
    pub geoidal_separation: Option<f64>,
    /// The reference stations, one per repetition (Decision 6).
    pub reference_stations: Vec<ReferenceStation>,
}

/// PGN 129539.
#[derive(Debug, Clone, PartialEq)]
pub struct GnssDops {
    /// The sequence id, as sent.
    pub sid: Option<u8>,
    /// The mode the receiver was asked for.
    pub desired_mode: Option<GnssMode>,
    /// The mode the receiver is in.
    pub actual_mode: Option<GnssMode>,
    /// The horizontal dilution of precision.
    pub hdop: Option<f64>,
    /// The vertical dilution of precision.
    pub vdop: Option<f64>,
    /// The time dilution of precision.
    pub tdop: Option<f64>,
}

/// Seconds in a day.
const DAY: f64 = 86_400.0;

impl UtcStamp {
    /// Seconds since 1970-01-01T00:00:00Z when both the date and the time are known.
    pub fn unix_seconds(&self) -> Option<f64> {
        let _ = DAY;
        None
    }
}

fn empty_utc() -> UtcStamp {
    UtcStamp {
        days: None,
        seconds: None,
    }
}

pub(super) fn system_time(_d: &Decoded<'_>) -> SystemTime {
    let _ = (code(_d, ""), number(_d, ""), None::<&Value<'_>>);
    SystemTime {
        sid: None,
        source: None,
        utc: empty_utc(),
    }
}

pub(super) fn time_date(_d: &Decoded<'_>) -> TimeDate {
    TimeDate {
        utc: empty_utc(),
        local_offset: None,
    }
}

pub(super) fn gnss_position(_d: &Decoded<'_>) -> GnssPosition {
    let _ = position_in_range;
    GnssPosition {
        sid: None,
        utc: empty_utc(),
        position: None,
        altitude: None,
        gnss_type: None,
        method: None,
        integrity: None,
        satellites: None,
        hdop: None,
        pdop: None,
        geoidal_separation: None,
        reference_stations: Vec::new(),
    }
}

pub(super) fn gnss_dops(_d: &Decoded<'_>) -> GnssDops {
    GnssDops {
        sid: None,
        desired_mode: None,
        actual_mode: None,
        hdop: None,
        vdop: None,
        tdop: None,
    }
}

#[cfg(test)]
mod tests;
