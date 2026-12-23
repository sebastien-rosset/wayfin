//! Typed values of station reports: tide, current, salinity, weather and moored buoy (SPEC-0062).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero.

use geodesy::{Angle, Position};

use super::gnss::{UtcStamp, lookup, utc_of};
use super::satellites::text;
use super::steering::DataMode;
use super::{Decoded, WindReference, code, number, position_in_range, unsigned_angle};

/// Which way the tide is going.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TideTendency {
    /// 0: falling.
    Falling,
    /// 1: rising.
    Rising,
}

impl TideTendency {
    /// The value of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Falling,
            1 => Self::Rising,
            _ => return None,
        })
    }
}

/// The state of the tidal stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloodState {
    /// 0: flood.
    Flood,
    /// 1: slack.
    Slack,
    /// 2: ebb.
    Ebb,
}

impl FloodState {
    /// The value of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Flood,
            1 => Self::Slack,
            2 => Self::Ebb,
            _ => return None,
        })
    }
}

/// PGN 130320: a tide station's report.
#[derive(Debug, Clone, PartialEq)]
pub struct TideStation {
    /// How the report was arrived at.
    pub mode: Option<DataMode>,
    /// When it was measured, UTC.
    pub measured: UtcStamp,
    /// Where the station is; needs both angles in range.
    pub position: Option<Position>,
    /// The station's identifier.
    pub station_id: Option<String>,
    /// The station's name.
    pub station_name: Option<String>,
    /// Rising or falling.
    pub tendency: Option<TideTendency>,
    /// Metres, signed as sent.
    pub level: Option<f64>,
    /// Standard deviation of the level, metres.
    pub level_deviation: Option<f64>,
}

/// PGN 130321: a salinity station's report.
#[derive(Debug, Clone, PartialEq)]
pub struct SalinityStation {
    /// How the report was arrived at.
    pub mode: Option<DataMode>,
    /// When it was measured, UTC.
    pub measured: UtcStamp,
    /// Where the station is; needs both angles in range.
    pub position: Option<Position>,
    /// The station's identifier.
    pub station_id: Option<String>,
    /// The station's name.
    pub station_name: Option<String>,
    /// A ratio (the message gives parts per thousand).
    pub salinity: Option<f64>,
    /// Kelvin.
    pub water_temperature: Option<f64>,
}

/// PGN 130322: a current station's report.
#[derive(Debug, Clone, PartialEq)]
pub struct CurrentStation {
    /// How the report was arrived at.
    pub mode: Option<DataMode>,
    /// When it was measured, UTC.
    pub measured: UtcStamp,
    /// Where the station is; needs both angles in range.
    pub position: Option<Position>,
    /// The station's identifier.
    pub station_id: Option<String>,
    /// The station's name.
    pub station_name: Option<String>,
    /// Flood, slack or ebb.
    pub flow: Option<FloodState>,
    /// The depth of the measurement, metres.
    pub depth: Option<f64>,
    /// Metres per second.
    pub speed: Option<f64>,
    /// The direction the current flows towards; the database names no north reference.
    pub direction: Option<Angle>,
    /// Kelvin.
    pub water_temperature: Option<f64>,
}

/// PGN 130323: a weather station's report.
#[derive(Debug, Clone, PartialEq)]
pub struct MeteorologicalStation {
    /// How the report was arrived at.
    pub mode: Option<DataMode>,
    /// When it was measured, UTC.
    pub measured: UtcStamp,
    /// Where the station is; needs both angles in range.
    pub position: Option<Position>,
    /// The station's identifier.
    pub station_id: Option<String>,
    /// The station's name.
    pub station_name: Option<String>,
    /// Metres per second.
    pub wind_speed: Option<f64>,
    /// What the wind direction is measured against.
    pub wind_reference: Option<WindReference>,
    /// Absent when the reference is.
    pub wind_direction: Option<Angle>,
    /// Metres per second.
    pub wind_gusts: Option<f64>,
    /// Pascals.
    pub pressure: Option<f64>,
    /// Kelvin.
    pub air_temperature: Option<f64>,
}

/// PGN 130324: a moored buoy's report.
#[derive(Debug, Clone, PartialEq)]
pub struct MooredBuoyStation {
    /// How the report was arrived at.
    pub mode: Option<DataMode>,
    /// When it was measured, UTC.
    pub measured: UtcStamp,
    /// Where the station is; needs both angles in range.
    pub position: Option<Position>,
    /// The station's identifier.
    pub station_id: Option<String>,
    /// Metres per second.
    pub wind_speed: Option<f64>,
    /// What the wind direction is measured against.
    pub wind_reference: Option<WindReference>,
    /// Absent when the reference is.
    pub wind_direction: Option<Angle>,
    /// Metres per second.
    pub wind_gusts: Option<f64>,
    /// Metres.
    pub wave_height: Option<f64>,
    /// The dominant period, seconds.
    pub wave_period: Option<f64>,
    /// Pascals.
    pub pressure: Option<f64>,
    /// Pascals per second, signed.
    pub pressure_tendency: Option<f64>,
    /// Kelvin.
    pub air_temperature: Option<f64>,
    /// Kelvin.
    pub water_temperature: Option<f64>,
}

fn position(d: &Decoded<'_>) -> Option<Position> {
    position_in_range(
        number(d, "stationLatitude")?,
        number(d, "stationLongitude")?,
    )
}

fn wind_reference(d: &Decoded<'_>) -> Option<WindReference> {
    Some(match code(d, "windReference")? {
        0 => WindReference::TrueNorth,
        1 => WindReference::MagneticNorth,
        2 => WindReference::Apparent,
        3 => WindReference::TrueBoat,
        4 => WindReference::TrueWater,
        _ => return None,
    })
}

pub(super) fn tide(d: &Decoded<'_>) -> TideStation {
    TideStation {
        mode: lookup(d, "mode", DataMode::from_code),
        measured: utc_of(d, "measurementDate", "measurementTime"),
        position: position(d),
        station_id: text(d, "stationId"),
        station_name: text(d, "stationName"),
        tendency: lookup(d, "tideTendency", TideTendency::from_code),
        level: number(d, "tideLevel"),
        level_deviation: number(d, "tideLevelStandardDeviation"),
    }
}

pub(super) fn salinity(d: &Decoded<'_>) -> SalinityStation {
    SalinityStation {
        mode: lookup(d, "mode", DataMode::from_code),
        measured: utc_of(d, "measurementDate", "measurementTime"),
        position: position(d),
        station_id: text(d, "stationId"),
        station_name: text(d, "stationName"),
        salinity: number(d, "salinity").map(|v| v * 0.001),
        water_temperature: number(d, "waterTemperature"),
    }
}

pub(super) fn current(d: &Decoded<'_>) -> CurrentStation {
    CurrentStation {
        mode: lookup(d, "mode", DataMode::from_code),
        measured: utc_of(d, "measurementDate", "measurementTime"),
        position: position(d),
        station_id: text(d, "stationId"),
        station_name: text(d, "stationName"),
        flow: lookup(d, "state", FloodState::from_code),
        depth: number(d, "measurementDepth"),
        speed: number(d, "currentSpeed"),
        direction: unsigned_angle(number(d, "currentFlowDirection")),
        water_temperature: number(d, "waterTemperature"),
    }
}

pub(super) fn meteorological(d: &Decoded<'_>) -> MeteorologicalStation {
    MeteorologicalStation {
        mode: lookup(d, "mode", DataMode::from_code),
        measured: utc_of(d, "measurementDate", "measurementTime"),
        position: position(d),
        station_id: text(d, "stationId"),
        station_name: text(d, "stationName"),
        wind_speed: number(d, "windSpeed"),
        wind_reference: wind_reference(d),
        wind_direction: wind_reference(d).and_then(|_| unsigned_angle(number(d, "windDirection"))),
        wind_gusts: number(d, "windGusts"),
        pressure: number(d, "atmosphericPressure"),
        air_temperature: number(d, "ambientTemperature"),
    }
}

pub(super) fn moored_buoy(d: &Decoded<'_>) -> MooredBuoyStation {
    MooredBuoyStation {
        mode: lookup(d, "mode", DataMode::from_code),
        measured: utc_of(d, "measurementDate", "measurementTime"),
        position: position(d),
        station_id: text(d, "stationId"),
        wind_speed: number(d, "windSpeed"),
        wind_reference: wind_reference(d),
        wind_direction: wind_reference(d).and_then(|_| unsigned_angle(number(d, "windDirection"))),
        wind_gusts: number(d, "windGusts"),
        wave_height: number(d, "waveHeight"),
        wave_period: number(d, "dominantWavePeriod"),
        pressure: number(d, "atmosphericPressure"),
        pressure_tendency: number(d, "pressureTendencyRate"),
        air_temperature: number(d, "airTemperature"),
        water_temperature: number(d, "waterTemperature"),
    }
}

#[cfg(test)]
mod tests;
