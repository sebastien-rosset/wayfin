//! Typed values for the six environment PGNs: temperature, humidity and pressure (SPEC-0035).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero.

use super::{Decoded, code, number};

/// Where a temperature was measured (the database's `TEMPERATURE_SOURCE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemperatureSource {
    /// 0: the sea.
    Sea,
    /// 1: outside.
    Outside,
    /// 2: inside.
    Inside,
    /// 3: the engine room.
    EngineRoom,
    /// 4: the main cabin.
    MainCabin,
    /// 5: a live well.
    LiveWell,
    /// 6: a bait well.
    BaitWell,
    /// 7: refrigeration.
    Refrigeration,
    /// 8: a heating system.
    HeatingSystem,
    /// 9: the dew point.
    DewPoint,
    /// 10: apparent wind chill.
    ApparentWindChill,
    /// 11: theoretical wind chill.
    TheoreticalWindChill,
    /// 12: heat index.
    HeatIndex,
    /// 13: a freezer.
    Freezer,
    /// 14: exhaust gas.
    ExhaustGas,
    /// 15: a shaft seal.
    ShaftSeal,
}

/// Where a humidity was measured (the database's `HUMIDITY_SOURCE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HumiditySource {
    /// 0: inside.
    Inside,
    /// 1: outside.
    Outside,
}

/// What a pressure is the pressure of (the database's `PRESSURE_SOURCE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PressureSource {
    /// 0: the atmosphere.
    Atmospheric,
    /// 1: water.
    Water,
    /// 2: steam.
    Steam,
    /// 3: compressed air.
    CompressedAir,
    /// 4: a hydraulic system.
    Hydraulic,
    /// 5: a filter.
    Filter,
    /// 6: an altimeter setting.
    AltimeterSetting,
    /// 7: oil.
    Oil,
    /// 8: fuel.
    Fuel,
}

impl TemperatureSource {
    /// The source of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Sea,
            1 => Self::Outside,
            2 => Self::Inside,
            3 => Self::EngineRoom,
            4 => Self::MainCabin,
            5 => Self::LiveWell,
            6 => Self::BaitWell,
            7 => Self::Refrigeration,
            8 => Self::HeatingSystem,
            9 => Self::DewPoint,
            10 => Self::ApparentWindChill,
            11 => Self::TheoreticalWindChill,
            12 => Self::HeatIndex,
            13 => Self::Freezer,
            14 => Self::ExhaustGas,
            15 => Self::ShaftSeal,
            _ => return None,
        })
    }
}

impl HumiditySource {
    /// The source of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        match code {
            0 => Some(Self::Inside),
            1 => Some(Self::Outside),
            _ => None,
        }
    }
}

impl PressureSource {
    /// The source of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Atmospheric,
            1 => Self::Water,
            2 => Self::Steam,
            3 => Self::CompressedAir,
            4 => Self::Hydraulic,
            5 => Self::Filter,
            6 => Self::AltimeterSetting,
            7 => Self::Oil,
            8 => Self::Fuel,
            _ => return None,
        })
    }
}

/// PGN 130311.
#[derive(Debug, Clone, PartialEq)]
pub struct Environment {
    /// Where the temperature was measured.
    pub temperature_source: Option<TemperatureSource>,
    /// The temperature, kelvin.
    pub temperature: Option<f64>,
    /// Where the humidity was measured.
    pub humidity_source: Option<HumiditySource>,
    /// The relative humidity, a ratio in [0, 1].
    pub humidity: Option<f64>,
    /// The atmospheric pressure, pascal.
    pub pressure: Option<f64>,
}

/// PGN 130310 (obsolete, still sent by older instruments).
#[derive(Debug, Clone, PartialEq)]
pub struct EnvironmentObsolete {
    /// The water temperature, kelvin.
    pub water_temperature: Option<f64>,
    /// The outside air temperature, kelvin.
    pub air_temperature: Option<f64>,
    /// The atmospheric pressure, pascal.
    pub pressure: Option<f64>,
}

/// PGN 130312.
#[derive(Debug, Clone, PartialEq)]
pub struct Temperature {
    /// The instance of the sensor.
    pub instance: Option<u8>,
    /// Where the temperature was measured.
    pub source: Option<TemperatureSource>,
    /// The temperature, kelvin.
    pub actual: Option<f64>,
    /// The temperature the sender is set to hold, kelvin.
    pub set: Option<f64>,
}

/// PGN 130313.
#[derive(Debug, Clone, PartialEq)]
pub struct Humidity {
    /// The instance of the sensor.
    pub instance: Option<u8>,
    /// Where the humidity was measured.
    pub source: Option<HumiditySource>,
    /// The relative humidity, a ratio in [0, 1].
    pub actual: Option<f64>,
    /// The humidity the sender is set to hold, a ratio in [0, 1].
    pub set: Option<f64>,
}

/// PGN 130314.
#[derive(Debug, Clone, PartialEq)]
pub struct Pressure {
    /// The instance of the sensor.
    pub instance: Option<u8>,
    /// What the pressure is the pressure of.
    pub source: Option<PressureSource>,
    /// The pressure, pascal.
    pub pressure: Option<f64>,
}

/// PGN 130316.
#[derive(Debug, Clone, PartialEq)]
pub struct TemperatureExtended {
    /// The instance of the sensor.
    pub instance: Option<u8>,
    /// Where the temperature was measured.
    pub source: Option<TemperatureSource>,
    /// The temperature, kelvin.
    pub temperature: Option<f64>,
    /// The temperature the sender is set to hold, kelvin.
    pub set: Option<f64>,
}

/// What the rounding of the product of a step and a count may add to a ratio at its limit.
const RATIO_SLACK: f64 = 1e-9;

/// A ratio from `low` to `high`, else absent; the rounding of the product of a step and a count at a
/// limit is pulled back to the limit (Decision 2 of SPEC-0035 and SPEC-0036).
pub(super) fn bounded(value: Option<f64>, low: f64, high: f64) -> Option<f64> {
    let v = value?;
    if (low - RATIO_SLACK..=high + RATIO_SLACK).contains(&v) {
        Some(v.clamp(low, high))
    } else {
        None
    }
}

/// A relative humidity as a ratio: from 0 to 1, else absent (Decision 2).
fn ratio(value: Option<f64>) -> Option<f64> {
    bounded(value, 0.0, 1.0)
}

fn instance(d: &Decoded<'_>) -> Option<u8> {
    number(d, "instance").and_then(|n| u8::try_from(n as u64).ok())
}

fn source<T>(d: &Decoded<'_>, id: &str, from: fn(u64) -> Option<T>) -> Option<T> {
    code(d, id).and_then(from)
}

pub(super) fn environment(d: &Decoded<'_>) -> Environment {
    Environment {
        temperature_source: source(d, "temperatureSource", TemperatureSource::from_code),
        temperature: number(d, "temperature"),
        humidity_source: source(d, "humiditySource", HumiditySource::from_code),
        humidity: ratio(number(d, "humidity")),
        pressure: number(d, "atmosphericPressure"),
    }
}

pub(super) fn environment_obsolete(d: &Decoded<'_>) -> EnvironmentObsolete {
    EnvironmentObsolete {
        water_temperature: number(d, "waterTemperature"),
        air_temperature: number(d, "outsideAmbientAirTemperature"),
        pressure: number(d, "atmosphericPressure"),
    }
}

pub(super) fn temperature(d: &Decoded<'_>) -> Temperature {
    Temperature {
        instance: instance(d),
        source: source(d, "source", TemperatureSource::from_code),
        actual: number(d, "actualTemperature"),
        set: number(d, "setTemperature"),
    }
}

pub(super) fn humidity(d: &Decoded<'_>) -> Humidity {
    Humidity {
        instance: instance(d),
        source: source(d, "source", HumiditySource::from_code),
        actual: ratio(number(d, "actualHumidity")),
        set: ratio(number(d, "setHumidity")),
    }
}

pub(super) fn pressure(d: &Decoded<'_>) -> Pressure {
    Pressure {
        instance: instance(d),
        source: source(d, "source", PressureSource::from_code),
        pressure: number(d, "pressure"),
    }
}

pub(super) fn temperature_extended(d: &Decoded<'_>) -> TemperatureExtended {
    TemperatureExtended {
        instance: instance(d),
        source: source(d, "source", TemperatureSource::from_code),
        temperature: number(d, "temperature"),
        set: number(d, "setTemperature"),
    }
}

#[cfg(test)]
mod tests;
