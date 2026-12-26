//! Typed values for the time and GNSS PGNs (SPEC-0037).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero.

use geodesy::Position;

use super::messages::{Message, Named};
use super::{Decoded, Typed, Value, code, number, position_in_range, small};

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
    /// Sent and not recognised: a number the database does not list, or "out of range". It is not live.
    Unrecognised,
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
/// Seconds of a day up to which a time is kept: the database's range, with room for a leap second.
const TIME_LIMIT: f64 = 86_401.0;
/// The largest local offset, seconds: 24 hours (Decision 3).
const OFFSET_LIMIT: f64 = 86_400.0;
/// The largest altitude, metres: 100 km (Decision 4).
const ALTITUDE_LIMIT: f64 = 100_000.0;

impl UtcStamp {
    /// Seconds since 1970-01-01T00:00:00Z when both the date and the time are known.
    pub fn unix_seconds(&self) -> Option<f64> {
        Some(f64::from(self.days?) * DAY + self.seconds?)
    }
}

/// A whole number of one byte, as sent.
pub(super) fn byte(d: &Decoded<'_>, id: &str) -> Option<u8> {
    number(d, id).and_then(|n| u8::try_from(n as u64).ok())
}

/// A date and a time from two fields of a message.
pub(super) fn utc_of(d: &Decoded<'_>, date: &str, time: &str) -> UtcStamp {
    utc_from(number(d, date), number(d, time))
}

/// A date and a time as a message gives them.
pub(super) fn utc_from(days: Option<f64>, seconds: Option<f64>) -> UtcStamp {
    UtcStamp {
        days: days.and_then(|n| u32::try_from(n as u64).ok()),
        seconds: seconds.filter(|s| (0.0..TIME_LIMIT).contains(s)),
    }
}

/// The value a code of a message stands for.
fn named<T>(sent: Option<Named>, from: fn(u64) -> Option<T>) -> Option<T> {
    sent.and_then(|s| from(s.code))
}

pub(super) fn lookup<T>(d: &Decoded<'_>, id: &str, from: fn(u64) -> Option<T>) -> Option<T> {
    code(d, id).and_then(from)
}

/// A mode or a method: one that the database does not list, or a sentinel other than "not
/// available", is unrecognised and not live (#500).
pub(super) fn recognised<T>(
    sent: Option<Named>,
    sentinel: bool,
    from: fn(u64) -> Option<T>,
    unrecognised: T,
) -> Option<T> {
    match sent {
        Some(named) => Some(from(named.code).unwrap_or(unrecognised)),
        None => sentinel.then_some(unrecognised),
    }
}

/// The value of a field of one repetition of a repeating set.
pub(super) fn at<'a>(d: &'a Decoded<'_>, id: &str, repetition: usize) -> Option<&'a Value<'a>> {
    d.fields
        .iter()
        .find(|f| f.info.id == id && f.repetition == repetition)
        .map(|f| &f.value)
}

/// The typed value of a time or position message. The rules have judged it (SPEC-0140).
pub(super) fn typed(message: &Message, method_sentinel: bool) -> Option<Typed> {
    Some(match message {
        Message::SystemTime(m) => Typed::SystemTime(SystemTime {
            sid: small(m.sid),
            source: named(m.source, TimeSource::from_code),
            utc: utc_from(m.date, m.time),
        }),
        Message::TimeDate(m) => Typed::TimeDate(TimeDate {
            utc: utc_from(m.date, m.time),
            local_offset: m.local_offset.filter(|o| o.abs() <= OFFSET_LIMIT),
        }),
        Message::GnssPositionData(m) => Typed::GnssPosition(GnssPosition {
            sid: small(m.sid),
            utc: utc_from(m.date, m.time),
            position: m
                .latitude
                .zip(m.longitude)
                .and_then(|(lat, lon)| position_in_range(lat, lon)),
            altitude: m.altitude.filter(|a| a.abs() <= ALTITUDE_LIMIT),
            gnss_type: named(m.gnss_type, GnssType::from_code),
            method: recognised(
                m.method,
                method_sentinel,
                GnssMethod::from_code,
                GnssMethod::Unrecognised,
            ),
            integrity: named(m.integrity, GnssIntegrity::from_code),
            satellites: small(m.number_of_svs),
            hdop: m.hdop.filter(|v| *v >= 0.0),
            pdop: m.pdop.filter(|v| *v >= 0.0),
            geoidal_separation: m.geoidal_separation,
            reference_stations: m
                .items
                .iter()
                .map(|i| ReferenceStation {
                    station_type: named(i.reference_station_type, GnssType::from_code),
                    id: small(i.reference_station_id),
                    age_of_correction: i.age_of_dgnss_corrections,
                })
                .collect(),
        }),
        Message::GnssDops(m) => Typed::GnssDops(GnssDops {
            sid: small(m.sid),
            desired_mode: named(m.desired_mode, GnssMode::from_code),
            actual_mode: named(m.actual_mode, GnssMode::from_code),
            hdop: m.hdop.filter(|v| *v >= 0.0),
            vdop: m.vdop.filter(|v| *v >= 0.0),
            tdop: m.tdop.filter(|v| *v >= 0.0),
        }),
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
