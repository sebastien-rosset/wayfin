//! Typed values for the engine, battery and tank PGNs (SPEC-0036).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero.

use super::messages::{Message, Named};
use super::{Decoded, Typed, code, number, small};

/// A warning of the first engine status word (the database's `ENGINE_STATUS_1`); the number is the bit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum EngineWarning {
    /// Bit 0.
    CheckEngine = 0,
    /// Bit 1.
    OverTemperature = 1,
    /// Bit 2.
    LowOilPressure = 2,
    /// Bit 3.
    LowOilLevel = 3,
    /// Bit 4.
    LowFuelPressure = 4,
    /// Bit 5.
    LowSystemVoltage = 5,
    /// Bit 6.
    LowCoolantLevel = 6,
    /// Bit 7.
    WaterFlow = 7,
    /// Bit 8.
    WaterInFuel = 8,
    /// Bit 9.
    ChargeIndicator = 9,
    /// Bit 10.
    PreheatIndicator = 10,
    /// Bit 11.
    HighBoostPressure = 11,
    /// Bit 12.
    RevLimitExceeded = 12,
    /// Bit 13.
    EgrSystem = 13,
    /// Bit 14.
    ThrottlePositionSensor = 14,
    /// Bit 15.
    EmergencyStop = 15,
}

/// A condition of the second engine status word (the database's `ENGINE_STATUS_2`); the number is the bit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum EngineCondition {
    /// Bit 0.
    WarningLevel1 = 0,
    /// Bit 1.
    WarningLevel2 = 1,
    /// Bit 2.
    PowerReduction = 2,
    /// Bit 3.
    MaintenanceNeeded = 3,
    /// Bit 4.
    EngineCommError = 4,
    /// Bit 5.
    SubOrSecondaryThrottle = 5,
    /// Bit 6.
    NeutralStartProtect = 6,
    /// Bit 7.
    EngineShuttingDown = 7,
}

impl EngineWarning {
    /// Every warning, in bit order.
    pub const ALL: [Self; 16] = [
        Self::CheckEngine,
        Self::OverTemperature,
        Self::LowOilPressure,
        Self::LowOilLevel,
        Self::LowFuelPressure,
        Self::LowSystemVoltage,
        Self::LowCoolantLevel,
        Self::WaterFlow,
        Self::WaterInFuel,
        Self::ChargeIndicator,
        Self::PreheatIndicator,
        Self::HighBoostPressure,
        Self::RevLimitExceeded,
        Self::EgrSystem,
        Self::ThrottlePositionSensor,
        Self::EmergencyStop,
    ];
}

impl EngineCondition {
    /// Every condition, in bit order.
    pub const ALL: [Self; 8] = [
        Self::WarningLevel1,
        Self::WarningLevel2,
        Self::PowerReduction,
        Self::MaintenanceNeeded,
        Self::EngineCommError,
        Self::SubOrSecondaryThrottle,
        Self::NeutralStartProtect,
        Self::EngineShuttingDown,
    ];
}

/// The first engine status word: 16 bits as sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineStatus1(pub u16);

/// The second engine status word: 16 bits as sent; the bits above 7 are named by nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineStatus2(pub u16);

impl EngineStatus1 {
    /// The bits as sent.
    pub fn bits(self) -> u16 {
        self.0
    }

    /// Whether the warning's bit is set.
    pub fn contains(self, warning: EngineWarning) -> bool {
        (self.0 >> (warning as u8)) & 1 == 1
    }

    /// The warnings whose bits are set, in bit order.
    pub fn flags(self) -> Vec<EngineWarning> {
        EngineWarning::ALL
            .into_iter()
            .filter(|w| self.contains(*w))
            .collect()
    }
}

impl EngineStatus2 {
    /// The bits as sent.
    pub fn bits(self) -> u16 {
        self.0
    }

    /// Whether the condition's bit is set.
    pub fn contains(self, condition: EngineCondition) -> bool {
        (self.0 >> (condition as u8)) & 1 == 1
    }

    /// The conditions whose bits are set, in bit order.
    pub fn flags(self) -> Vec<EngineCondition> {
        EngineCondition::ALL
            .into_iter()
            .filter(|c| self.contains(*c))
            .collect()
    }
}

/// What a tank holds (the database's `TANK_TYPE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FluidType {
    /// 0.
    Fuel,
    /// 1.
    FreshWater,
    /// 2.
    GrayWater,
    /// 3.
    LiveWell,
    /// 4.
    Oil,
    /// 5.
    BlackWater,
}

/// What a DC source is (the database's `DC_SOURCE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DcType {
    /// 0.
    Battery,
    /// 1.
    Alternator,
    /// 2.
    Convertor,
    /// 3.
    SolarCell,
    /// 4.
    WindGenerator,
}

impl FluidType {
    /// The type of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Fuel,
            1 => Self::FreshWater,
            2 => Self::GrayWater,
            3 => Self::LiveWell,
            4 => Self::Oil,
            5 => Self::BlackWater,
            _ => return None,
        })
    }
}

impl DcType {
    /// The type of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Battery,
            1 => Self::Alternator,
            2 => Self::Convertor,
            3 => Self::SolarCell,
            4 => Self::WindGenerator,
            _ => return None,
        })
    }
}

/// PGN 127488.
#[derive(Debug, Clone, PartialEq)]
pub struct EngineRapid {
    /// The engine, as sent.
    pub instance: Option<u8>,
    /// The engine speed, rad/s.
    pub speed: Option<f64>,
    /// The boost pressure, pascal.
    pub boost_pressure: Option<f64>,
    /// The tilt or trim, a ratio in [-1, 1].
    pub tilt_trim: Option<f64>,
}

/// PGN 127489.
#[derive(Debug, Clone, PartialEq)]
pub struct EngineDynamic {
    /// The engine, as sent.
    pub instance: Option<u8>,
    /// The oil pressure, pascal.
    pub oil_pressure: Option<f64>,
    /// The oil temperature, kelvin.
    pub oil_temperature: Option<f64>,
    /// The temperature, kelvin.
    pub temperature: Option<f64>,
    /// The alternator potential, volts.
    pub alternator_potential: Option<f64>,
    /// The fuel rate, m^3/s.
    pub fuel_rate: Option<f64>,
    /// The total engine hours, seconds.
    pub total_hours: Option<f64>,
    /// The coolant pressure, pascal.
    pub coolant_pressure: Option<f64>,
    /// The fuel pressure, pascal.
    pub fuel_pressure: Option<f64>,
    /// The first status word.
    pub status1: Option<EngineStatus1>,
    /// The second status word.
    pub status2: Option<EngineStatus2>,
    /// The engine load, a ratio in [0, 1].
    pub load: Option<f64>,
    /// The engine torque, a ratio in [-1, 1].
    pub torque: Option<f64>,
}

/// PGN 127505.
#[derive(Debug, Clone, PartialEq)]
pub struct FluidLevel {
    /// The tank, as sent.
    pub instance: Option<u8>,
    /// What the tank holds.
    pub fluid: Option<FluidType>,
    /// The level, a ratio in [0, 1].
    pub level: Option<f64>,
    /// The capacity, m^3.
    pub capacity: Option<f64>,
}

/// PGN 127506.
#[derive(Debug, Clone, PartialEq)]
pub struct DcStatus {
    /// The source, as sent.
    pub instance: Option<u8>,
    /// What the source is.
    pub dc_type: Option<DcType>,
    /// The state of charge, a ratio in [0, 1].
    pub state_of_charge: Option<f64>,
    /// The state of health, a ratio in [0, 1].
    pub state_of_health: Option<f64>,
    /// The time remaining, seconds.
    pub time_remaining: Option<f64>,
    /// The ripple voltage, volts.
    pub ripple_voltage: Option<f64>,
    /// The remaining capacity, coulombs.
    pub remaining_capacity: Option<f64>,
}

/// PGN 127508.
#[derive(Debug, Clone, PartialEq)]
pub struct Battery {
    /// The battery, as sent.
    pub instance: Option<u8>,
    /// The voltage, volts.
    pub voltage: Option<f64>,
    /// The current, amperes, the sign as sent.
    pub current: Option<f64>,
    /// The temperature, kelvin.
    pub temperature: Option<f64>,
}

/// A field's quantity or code as a byte: an instance is a quantity in some PGNs and a lookup in others.
/// The instance of a message still read by its own decoder.
pub(super) fn instance(d: &Decoded<'_>) -> Option<u8> {
    number(d, "instance")
        .map(|n| n as u64)
        .or_else(|| code(d, "instance"))
        .and_then(|n| u8::try_from(n).ok())
}

fn instance_of(sent: Option<Named>) -> Option<u8> {
    small(sent.map(|i| i.code))
}

/// The typed value of an engine, battery or tank message. The rules have judged it (SPEC-0140).
pub(super) fn typed(message: &Message) -> Option<Typed> {
    Some(match message {
        Message::EngineParametersRapidUpdate(m) => Typed::EngineRapid(EngineRapid {
            instance: instance_of(m.instance),
            speed: m.speed,
            boost_pressure: m.boost_pressure,
            tilt_trim: m.tilt_trim,
        }),
        Message::EngineParametersDynamic(m) => Typed::EngineDynamic(EngineDynamic {
            instance: instance_of(m.instance),
            oil_pressure: m.oil_pressure,
            oil_temperature: m.oil_temperature,
            temperature: m.temperature,
            alternator_potential: m.alternator_potential,
            fuel_rate: m.fuel_rate,
            total_hours: m.total_engine_hours,
            coolant_pressure: m.coolant_pressure,
            fuel_pressure: m.fuel_pressure,
            status1: small(m.discrete_status1).map(EngineStatus1),
            status2: small(m.discrete_status2).map(EngineStatus2),
            load: m.engine_load,
            torque: m.engine_torque,
        }),
        Message::FluidLevel(m) => Typed::FluidLevel(FluidLevel {
            instance: small(m.instance),
            fluid: m.type_.and_then(|t| FluidType::from_code(t.code)),
            level: m.level,
            capacity: m.capacity,
        }),
        Message::DcDetailedStatus(m) => Typed::DcStatus(DcStatus {
            instance: small(m.instance),
            dc_type: m.dc_type.and_then(|t| DcType::from_code(t.code)),
            state_of_charge: m.state_of_charge,
            state_of_health: m.state_of_health,
            time_remaining: m.time_remaining,
            ripple_voltage: m.ripple_voltage,
            remaining_capacity: m.remaining_capacity,
        }),
        Message::BatteryStatus(m) => Typed::Battery(Battery {
            instance: small(m.instance),
            voltage: m.voltage,
            current: m.current,
            temperature: m.temperature,
        }),
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
