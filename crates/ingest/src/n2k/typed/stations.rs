//! Typed values of station reports: tide, current, salinity, weather and moored buoy (SPEC-0062).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero.

use super::gnss::{UtcStamp, utc_from};
use super::messages::{Message, Named};
use super::satellites::non_empty as text;
use super::{Typed, WindReference, position_in_range, unsigned_angle};
use geodesy::{Angle, Position};

use super::steering::DataMode;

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

fn lookup<T>(sent: Option<Named>, from: fn(u64) -> Option<T>) -> Option<T> {
    sent.and_then(|s| from(s.code))
}

fn position(latitude: Option<f64>, longitude: Option<f64>) -> Option<Position> {
    position_in_range(latitude?, longitude?)
}

fn wind_reference(sent: Option<Named>) -> Option<WindReference> {
    Some(match sent?.code {
        0 => WindReference::TrueNorth,
        1 => WindReference::MagneticNorth,
        2 => WindReference::Apparent,
        3 => WindReference::TrueBoat,
        4 => WindReference::TrueWater,
        _ => return None,
    })
}

/// The typed value of a station report message. The rules have judged it (SPEC-0140).
pub(super) fn typed(message: &Message) -> Option<Typed> {
    Some(match message {
        Message::TideStationData(m) => Typed::TideStation(TideStation {
            mode: lookup(m.mode, DataMode::from_code),
            measured: utc_from(m.measurement_date, m.measurement_time),
            position: position(m.station_latitude, m.station_longitude),
            station_id: text(m.station_id.as_ref()),
            station_name: text(m.station_name.as_ref()),
            tendency: lookup(m.tide_tendency, TideTendency::from_code),
            level: m.tide_level,
            level_deviation: m.tide_level_standard_deviation,
        }),
        Message::SalinityStationData(m) => Typed::SalinityStation(SalinityStation {
            mode: lookup(m.mode, DataMode::from_code),
            measured: utc_from(m.measurement_date, m.measurement_time),
            position: position(m.station_latitude, m.station_longitude),
            station_id: text(m.station_id.as_ref()),
            station_name: text(m.station_name.as_ref()),
            salinity: m.salinity.map(|v| v * 0.001),
            water_temperature: m.water_temperature,
        }),
        Message::CurrentStationData(m) => Typed::CurrentStation(CurrentStation {
            mode: lookup(m.mode, DataMode::from_code),
            measured: utc_from(m.measurement_date, m.measurement_time),
            position: position(m.station_latitude, m.station_longitude),
            station_id: text(m.station_id.as_ref()),
            station_name: text(m.station_name.as_ref()),
            flow: lookup(m.state, FloodState::from_code),
            depth: m.measurement_depth,
            speed: m.current_speed,
            direction: unsigned_angle(m.current_flow_direction),
            water_temperature: m.water_temperature,
        }),
        Message::MeteorologicalStationData(m) => {
            Typed::MeteorologicalStation(MeteorologicalStation {
                mode: lookup(m.mode, DataMode::from_code),
                measured: utc_from(m.measurement_date, m.measurement_time),
                position: position(m.station_latitude, m.station_longitude),
                station_id: text(m.station_id.as_ref()),
                station_name: text(m.station_name.as_ref()),
                wind_speed: m.wind_speed,
                wind_reference: wind_reference(m.wind_reference),
                wind_direction: wind_reference(m.wind_reference)
                    .and_then(|_| unsigned_angle(m.wind_direction)),
                wind_gusts: m.wind_gusts,
                pressure: m.atmospheric_pressure,
                air_temperature: m.ambient_temperature,
            })
        }
        Message::MooredBuoyStationData(m) => Typed::MooredBuoyStation(MooredBuoyStation {
            mode: lookup(m.mode, DataMode::from_code),
            measured: utc_from(m.measurement_date, m.measurement_time),
            position: position(m.station_latitude, m.station_longitude),
            station_id: text(m.station_id.as_ref()),
            wind_speed: m.wind_speed,
            wind_reference: wind_reference(m.wind_reference),
            wind_direction: wind_reference(m.wind_reference)
                .and_then(|_| unsigned_angle(m.wind_direction)),
            wind_gusts: m.wind_gusts,
            wave_height: m.wave_height,
            wave_period: m.dominant_wave_period,
            pressure: m.atmospheric_pressure,
            pressure_tendency: m.pressure_tendency_rate,
            air_temperature: m.air_temperature,
            water_temperature: m.water_temperature,
        }),
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
