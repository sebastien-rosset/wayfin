//! Typed values for the satellites in view and the datum (SPEC-0039).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero.

use core::f64::consts::PI;

use geodesy::Angle;

use super::gnss::{at, byte, lookup};
use super::{Decoded, RANGE_SLACK, Value, number, signed_angle, unsigned_angle};

/// When the range residuals were calculated (the database's `RANGE_RESIDUAL_MODE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeResidualMode {
    /// 0: the residuals were used to calculate the position.
    UsedForPosition,
    /// 1: the residuals were calculated after the position.
    CalculatedAfterPosition,
}

/// What a receiver does with a satellite (the database's `SATELLITE_STATUS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SatelliteStatus {
    /// 0: not tracked.
    NotTracked,
    /// 1: tracked.
    Tracked,
    /// 2: used in the position.
    Used,
    /// 3: not tracked, with a differential correction.
    NotTrackedDiff,
    /// 4: tracked, with a differential correction.
    TrackedDiff,
    /// 5: used in the position, with a differential correction.
    UsedDiff,
}

/// The constellation a satellite belongs to (the database's `GNSS_SYSTEM`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GnssSystem {
    /// 0: GPS.
    Gps,
    /// 1: GLONASS.
    Glonass,
    /// 2: Galileo.
    Galileo,
    /// 3: BeiDou.
    BeiDou,
    /// 4: QZSS.
    Qzss,
}

impl RangeResidualMode {
    /// The mode of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        match code {
            0 => Some(Self::UsedForPosition),
            1 => Some(Self::CalculatedAfterPosition),
            _ => None,
        }
    }
}

impl SatelliteStatus {
    /// The status of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::NotTracked,
            1 => Self::Tracked,
            2 => Self::Used,
            3 => Self::NotTrackedDiff,
            4 => Self::TrackedDiff,
            5 => Self::UsedDiff,
            _ => return None,
        })
    }
}

impl GnssSystem {
    /// The system of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Gps,
            1 => Self::Glonass,
            2 => Self::Galileo,
            3 => Self::BeiDou,
            4 => Self::Qzss,
            _ => return None,
        })
    }
}

/// One satellite of PGN 129540.
#[derive(Debug, Clone, PartialEq)]
pub struct Satellite {
    /// The pseudo-random number of the satellite, as sent; not unique across systems.
    pub prn: Option<u8>,
    /// The elevation above the horizon, within a quarter turn either way (Decision 1).
    pub elevation: Option<Angle>,
    /// The azimuth, in [0, 2π).
    pub azimuth: Option<Angle>,
    /// The signal-to-noise ratio, decibels as sent (Decision 3).
    pub snr: Option<f64>,
    /// The range residual, metres.
    pub range_residual: Option<f64>,
    /// What the receiver does with the satellite.
    pub status: Option<SatelliteStatus>,
    /// The constellation the satellite belongs to.
    pub system: Option<GnssSystem>,
}

/// PGN 129540.
#[derive(Debug, Clone, PartialEq)]
pub struct SatellitesInView {
    /// The sequence id, as sent.
    pub sid: Option<u8>,
    /// When the range residuals were calculated.
    pub range_residual_mode: Option<RangeResidualMode>,
    /// The number of satellites the message says it holds.
    pub announced: Option<u8>,
    /// The satellites the payload holds, in order (Decision 2).
    pub satellites: Vec<Satellite>,
}

/// PGN 129044.
#[derive(Debug, Clone, PartialEq)]
pub struct Datum {
    /// The local datum, as text of up to four characters (Decision 4).
    pub local_datum: Option<String>,
    /// The latitude offset from the reference datum, within a quarter turn either way.
    pub delta_latitude: Option<Angle>,
    /// The longitude offset from the reference datum, within half a turn either way.
    pub delta_longitude: Option<Angle>,
    /// The altitude offset from the reference datum, metres.
    pub delta_altitude: Option<f64>,
    /// The reference datum, as text of up to four characters (Decision 4).
    pub reference_datum: Option<String>,
}

/// An angle within a quarter turn either way (Decision 1).
fn quarter_turn(radians: Option<f64>) -> Option<Angle> {
    radians
        .filter(|r| r.abs() <= PI / 2.0 + RANGE_SLACK)
        .map(|r| Angle::from_radians(r.clamp(-PI / 2.0, PI / 2.0)))
}

/// The text of a field, when it is not empty.
pub(super) fn text(d: &Decoded<'_>, id: &str) -> Option<String> {
    match &d.fields.iter().find(|f| f.info.id == id)?.value {
        Value::Text(t) if !t.is_empty() => Some(t.clone()),
        _ => None,
    }
}

/// An AIS text as NMEA 0183 reads it: it ends at the first `@`, and the spaces that pad it at its end
/// are not part of it.
pub(super) fn ais_text(d: &Decoded<'_>, id: &str) -> Option<String> {
    let sent = text(d, id)?;
    let trimmed = ais_cut(&sent);
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// An AIS text without what pads it.
pub(crate) fn ais_cut(sent: &str) -> &str {
    let end = sent.find('@').unwrap_or(sent.len());
    sent[..end].trim_end_matches(' ')
}

fn satellite(d: &Decoded<'_>, n: usize) -> Satellite {
    let number_at = |id: &str| match at(d, id, n) {
        Some(Value::Number(v)) => Some(*v),
        _ => None,
    };
    let code_at = |id: &str| match at(d, id, n) {
        Some(Value::Code(c)) => Some(*c),
        _ => None,
    };
    Satellite {
        prn: number_at("prn").and_then(|v| u8::try_from(v as u64).ok()),
        elevation: quarter_turn(number_at("elevation")),
        azimuth: unsigned_angle(number_at("azimuth")),
        snr: number_at("snr"),
        range_residual: number_at("rangeResiduals"),
        status: code_at("status").and_then(SatelliteStatus::from_code),
        system: code_at("gnssSystem").and_then(GnssSystem::from_code),
    }
}

pub(super) fn satellites_in_view(d: &Decoded<'_>) -> SatellitesInView {
    let count = d.fields.iter().filter(|f| f.info.id == "prn").count();
    SatellitesInView {
        sid: byte(d, "sid"),
        range_residual_mode: lookup(d, "rangeResidualMode", RangeResidualMode::from_code),
        announced: byte(d, "satsInView"),
        satellites: (0..count).map(|n| satellite(d, n)).collect(),
    }
}

pub(super) fn datum(d: &Decoded<'_>) -> Datum {
    Datum {
        local_datum: text(d, "localDatum"),
        delta_latitude: quarter_turn(number(d, "deltaLatitude")),
        delta_longitude: signed_angle(number(d, "deltaLongitude")),
        delta_altitude: number(d, "deltaAltitude"),
        reference_datum: text(d, "referenceDatum"),
    }
}

#[cfg(test)]
mod tests;
