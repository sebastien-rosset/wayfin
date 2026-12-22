//! Typed values for the six environment PGNs: temperature, humidity and pressure (SPEC-0035).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero.

use super::Decoded;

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
        let _ = code;
        None
    }
}

impl HumiditySource {
    /// The source of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        let _ = code;
        None
    }
}

impl PressureSource {
    /// The source of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        let _ = code;
        None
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

pub(super) fn environment(_d: &Decoded<'_>) -> Environment {
    Environment {
        temperature_source: None,
        temperature: None,
        humidity_source: None,
        humidity: None,
        pressure: None,
    }
}

pub(super) fn environment_obsolete(_d: &Decoded<'_>) -> EnvironmentObsolete {
    EnvironmentObsolete {
        water_temperature: None,
        air_temperature: None,
        pressure: None,
    }
}

pub(super) fn temperature(_d: &Decoded<'_>) -> Temperature {
    Temperature {
        instance: None,
        source: None,
        actual: None,
        set: None,
    }
}

pub(super) fn humidity(_d: &Decoded<'_>) -> Humidity {
    Humidity {
        instance: None,
        source: None,
        actual: None,
        set: None,
    }
}

pub(super) fn pressure(_d: &Decoded<'_>) -> Pressure {
    Pressure {
        instance: None,
        source: None,
        pressure: None,
    }
}

pub(super) fn temperature_extended(_d: &Decoded<'_>) -> TemperatureExtended {
    TemperatureExtended {
        instance: None,
        source: None,
        temperature: None,
        set: None,
    }
}

#[cfg(test)]
mod tests;
