//! Typed values of station reports: tide, current, salinity, weather and moored buoy (SPEC-0061).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero.

use geodesy::{Angle, Position};

use super::gnss::UtcStamp;
use super::steering::DataMode;
use super::{Decoded, WindReference};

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

pub(super) fn tide(_d: &Decoded<'_>) -> TideStation {
    TideStation {
        mode: None,
        measured: UtcStamp {
            days: None,
            seconds: None,
        },
        position: None,
        station_id: None,
        station_name: None,
        tendency: None,
        level: None,
        level_deviation: None,
    }
}

pub(super) fn salinity(_d: &Decoded<'_>) -> SalinityStation {
    SalinityStation {
        mode: None,
        measured: UtcStamp {
            days: None,
            seconds: None,
        },
        position: None,
        station_id: None,
        station_name: None,
        salinity: None,
        water_temperature: None,
    }
}

pub(super) fn current(_d: &Decoded<'_>) -> CurrentStation {
    CurrentStation {
        mode: None,
        measured: UtcStamp {
            days: None,
            seconds: None,
        },
        position: None,
        station_id: None,
        station_name: None,
        flow: None,
        depth: None,
        speed: None,
        direction: None,
        water_temperature: None,
    }
}

pub(super) fn meteorological(_d: &Decoded<'_>) -> MeteorologicalStation {
    MeteorologicalStation {
        mode: None,
        measured: UtcStamp {
            days: None,
            seconds: None,
        },
        position: None,
        station_id: None,
        station_name: None,
        wind_speed: None,
        wind_reference: None,
        wind_direction: None,
        wind_gusts: None,
        pressure: None,
        air_temperature: None,
    }
}

pub(super) fn moored_buoy(_d: &Decoded<'_>) -> MooredBuoyStation {
    MooredBuoyStation {
        mode: None,
        measured: UtcStamp {
            days: None,
            seconds: None,
        },
        position: None,
        station_id: None,
        wind_speed: None,
        wind_reference: None,
        wind_direction: None,
        wind_gusts: None,
        wave_height: None,
        wave_period: None,
        pressure: None,
        pressure_tendency: None,
        air_temperature: None,
        water_temperature: None,
    }
}

#[cfg(test)]
mod tests;
