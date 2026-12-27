//! Typed values of chargers, inverters, batteries and automatic generator start (SPEC-0055).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. These are values read from the bus: nothing is configured, switched, started or stopped.

use super::messages::{Message, Named};
use super::{Typed, small};

/// What a charger is doing (the database's `CHARGER_STATE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChargerState {
    /// 0.
    NotCharging,
    /// 1.
    Bulk,
    /// 2.
    Absorption,
    /// 3.
    Overcharge,
    /// 4.
    Equalise,
    /// 5.
    Float,
    /// 6.
    NoFloat,
    /// 7.
    ConstantVi,
    /// 8.
    Disabled,
    /// 9.
    Fault,
}

impl ChargerState {
    /// The value of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::NotCharging,
            1 => Self::Bulk,
            2 => Self::Absorption,
            3 => Self::Overcharge,
            4 => Self::Equalise,
            5 => Self::Float,
            6 => Self::NoFloat,
            7 => Self::ConstantVi,
            8 => Self::Disabled,
            9 => Self::Fault,
            _ => return None,
        })
    }
}

/// How a charger works with others (the database's `CHARGER_MODE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChargerMode {
    /// 0.
    Standalone,
    /// 1.
    Primary,
    /// 2.
    Secondary,
    /// 3.
    Echo,
}

impl ChargerMode {
    /// The value of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Standalone,
            1 => Self::Primary,
            2 => Self::Secondary,
            3 => Self::Echo,
            _ => return None,
        })
    }
}

/// The charging algorithm (the database's `CHARGING_ALGORITHM`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChargingAlgorithm {
    /// 0.
    Trickle,
    /// 1.
    ConstantVoltageConstantCurrent,
    /// 2.
    TwoStage,
    /// 3.
    ThreeStage,
}

impl ChargingAlgorithm {
    /// The value of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Trickle,
            1 => Self::ConstantVoltageConstantCurrent,
            2 => Self::TwoStage,
            3 => Self::ThreeStage,
            _ => return None,
        })
    }
}

/// How warm a device estimates it is (the database's `DEVICE_TEMP_STATE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceTemperature {
    /// 0.
    Cold,
    /// 1.
    Warm,
    /// 2.
    Hot,
}

impl DeviceTemperature {
    /// The value of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Cold,
            1 => Self::Warm,
            2 => Self::Hot,
            _ => return None,
        })
    }
}

/// What an inverter is doing (the database's `INVERTER_STATE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InverterState {
    /// 0.
    Invert,
    /// 1.
    AcPassthrough,
    /// 2.
    LoadSense,
    /// 3.
    Fault,
    /// 4.
    Disabled,
}

impl InverterState {
    /// The value of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Invert,
            1 => Self::AcPassthrough,
            2 => Self::LoadSense,
            3 => Self::Fault,
            4 => Self::Disabled,
            _ => return None,
        })
    }
}

/// How an inverter works with others (the database's `INVERTER_MODE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InverterMode {
    /// 0.
    Standalone,
    /// 1.
    SeriesMaster,
    /// 2.
    SeriesSlave,
    /// 3.
    ParallelMaster,
    /// 4.
    ParallelSlave,
}

impl InverterMode {
    /// The value of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Standalone,
            1 => Self::SeriesMaster,
            2 => Self::SeriesSlave,
            3 => Self::ParallelMaster,
            4 => Self::ParallelSlave,
            _ => return None,
        })
    }
}

/// The mode of an automatic generator start (the database's `AGS_MODE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgsMode {
    /// 0.
    Off,
    /// 1.
    On,
    /// 2.
    Automatic,
}

impl AgsMode {
    /// The value of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Off,
            1 => Self::On,
            2 => Self::Automatic,
            _ => return None,
        })
    }
}

/// The construction of a battery (the database's `BATTERY_TYPE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatteryType {
    /// 0.
    Flooded,
    /// 1.
    Gel,
    /// 2.
    Agm,
}

impl BatteryType {
    /// The value of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Flooded,
            1 => Self::Gel,
            2 => Self::Agm,
            _ => return None,
        })
    }
}

/// The chemistry of a battery (the database's `BATTERY_CHEMISTRY`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatteryChemistry {
    /// 0.
    LeadAcid,
    /// 1.
    Lithium,
    /// 2.
    NickelCadmium,
    /// 3.
    ZincOxide,
    /// 4.
    NickelMetalHydride,
}

impl BatteryChemistry {
    /// The value of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::LeadAcid,
            1 => Self::Lithium,
            2 => Self::NickelCadmium,
            3 => Self::ZincOxide,
            4 => Self::NickelMetalHydride,
            _ => return None,
        })
    }
}

/// The state of an automatic generator start (the database's `AGS_OPERATING_STATE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgsOperatingState {
    /// 0.
    QuietTime,
    /// 1.
    AutoOn,
    /// 2.
    AutoOff,
    /// 3.
    ManualOn,
    /// 4.
    ManualOff,
    /// 5.
    GeneratorShutdown,
    /// 6.
    ExternalShutdown,
    /// 7.
    Fault,
    /// 8.
    Suspend,
    /// 9.
    NotOperating,
}

impl AgsOperatingState {
    /// The value of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::QuietTime,
            1 => Self::AutoOn,
            2 => Self::AutoOff,
            3 => Self::ManualOn,
            4 => Self::ManualOff,
            5 => Self::GeneratorShutdown,
            6 => Self::ExternalShutdown,
            7 => Self::Fault,
            8 => Self::Suspend,
            9 => Self::NotOperating,
            _ => return None,
        })
    }
}

/// What a generator is doing (the database's `AGS_GENERATING_STATE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeneratorState {
    /// 0.
    Preheating,
    /// 1.
    StartDelay,
    /// 2.
    Cranking,
    /// 3.
    StarterCooling,
    /// 4.
    WarmingUp,
    /// 5.
    CoolingDown,
    /// 6.
    SpinningUp,
    /// 7.
    ShutdownBypass,
    /// 8.
    Stopping,
    /// 9.
    Running,
    /// 10.
    Stopped,
    /// 11.
    CrankDelay,
}

impl GeneratorState {
    /// The value of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Preheating,
            1 => Self::StartDelay,
            2 => Self::Cranking,
            3 => Self::StarterCooling,
            4 => Self::WarmingUp,
            5 => Self::CoolingDown,
            6 => Self::SpinningUp,
            7 => Self::ShutdownBypass,
            8 => Self::Stopping,
            9 => Self::Running,
            10 => Self::Stopped,
            11 => Self::CrankDelay,
            _ => return None,
        })
    }
}

/// Why a generator was started (the database's `AGS_ON_REASON`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeneratorOnReason {
    /// 0.
    NotOn,
    /// 1.
    DcVoltageLow,
    /// 2.
    StateOfChargeLow,
    /// 3.
    AcCurrentHigh,
    /// 4.
    ContactClosed,
    /// 5.
    ManualOn,
    /// 6.
    Exercise,
    /// 7.
    NonQuietTime,
    /// 8.
    ExternalOnViaAgs,
    /// 9.
    ExternalOnViaGenerator,
    /// 10.
    UnableToStop,
}

impl GeneratorOnReason {
    /// The value of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::NotOn,
            1 => Self::DcVoltageLow,
            2 => Self::StateOfChargeLow,
            3 => Self::AcCurrentHigh,
            4 => Self::ContactClosed,
            5 => Self::ManualOn,
            6 => Self::Exercise,
            7 => Self::NonQuietTime,
            8 => Self::ExternalOnViaAgs,
            9 => Self::ExternalOnViaGenerator,
            10 => Self::UnableToStop,
            _ => return None,
        })
    }
}

/// Why a generator was stopped (the database's `AGS_OFF_REASON`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeneratorOffReason {
    /// 0.
    NotOff,
    /// 1.
    DcVoltageHigh,
    /// 2.
    StateOfChargeHigh,
    /// 3.
    AcCurrentLow,
    /// 4.
    ContactOpened,
    /// 5.
    ReachedAbsorption,
    /// 6.
    ReachedFloat,
    /// 7.
    ManualOff,
    /// 8.
    MaxRunTime,
    /// 9.
    MaxAutoCycle,
    /// 10.
    ExerciseDone,
    /// 11.
    QuietTime,
    /// 12.
    ExternalOffViaAgs,
    /// 13.
    SafeMode,
    /// 14.
    ExternalOffViaGenerator,
    /// 15.
    ExternalShutdown,
    /// 16.
    AutoOff,
    /// 17.
    Fault,
    /// 18.
    UnableToStart,
}

impl GeneratorOffReason {
    /// The value of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::NotOff,
            1 => Self::DcVoltageHigh,
            2 => Self::StateOfChargeHigh,
            3 => Self::AcCurrentLow,
            4 => Self::ContactOpened,
            5 => Self::ReachedAbsorption,
            6 => Self::ReachedFloat,
            7 => Self::ManualOff,
            8 => Self::MaxRunTime,
            9 => Self::MaxAutoCycle,
            10 => Self::ExerciseDone,
            11 => Self::QuietTime,
            12 => Self::ExternalOffViaAgs,
            13 => Self::SafeMode,
            14 => Self::ExternalOffViaGenerator,
            15 => Self::ExternalShutdown,
            16 => Self::AutoOff,
            17 => Self::Fault,
            18 => Self::UnableToStart,
            _ => return None,
        })
    }
}

/// PGN 127507: what a charger is doing.
#[derive(Debug, Clone, PartialEq)]
pub struct ChargerStatus {
    /// The charger instance.
    pub instance: Option<u8>,
    /// The instance of the battery it charges.
    pub battery_instance: Option<u8>,
    /// What it is doing.
    pub state: Option<ChargerState>,
    /// How it works with others.
    pub mode: Option<ChargerMode>,
    /// Whether it is on.
    pub enabled: Option<bool>,
    /// Whether an equalization is pending.
    pub equalization_pending: Option<bool>,
    /// Seconds of equalization left.
    pub equalization_time_remaining: Option<f64>,
}

/// PGN 127509: what an inverter is doing.
#[derive(Debug, Clone, PartialEq)]
pub struct InverterStatus {
    /// The inverter instance.
    pub instance: Option<u8>,
    /// The instance of its AC output.
    pub ac_instance: Option<u8>,
    /// The instance of its DC input.
    pub dc_instance: Option<u8>,
    /// What it is doing.
    pub state: Option<InverterState>,
    /// Whether it is on.
    pub enabled: Option<bool>,
}

/// PGN 127510: how a charger is set.
#[derive(Debug, Clone, PartialEq)]
pub struct ChargerConfiguration {
    /// The charger instance.
    pub instance: Option<u8>,
    /// The instance of the battery it charges.
    pub battery_instance: Option<u8>,
    /// Whether it is enabled.
    pub enabled: Option<bool>,
    /// The current limit as a ratio in [0, 1].
    pub charge_current_limit: Option<f64>,
    /// The charging algorithm.
    pub algorithm: Option<ChargingAlgorithm>,
    /// How it works with others.
    pub mode: Option<ChargerMode>,
    /// The estimated temperature.
    pub temperature: Option<DeviceTemperature>,
    /// Whether one equalization is enabled.
    pub equalize_once: Option<bool>,
    /// Whether overcharge is enabled.
    pub overcharge: Option<bool>,
    /// The equalization time in seconds.
    pub equalize_time: Option<f64>,
}

/// PGN 127511: how an inverter is set.
#[derive(Debug, Clone, PartialEq)]
pub struct InverterConfiguration {
    /// The inverter instance.
    pub instance: Option<u8>,
    /// The instance of its AC output.
    pub ac_instance: Option<u8>,
    /// The instance of its DC input.
    pub dc_instance: Option<u8>,
    /// Whether it is enabled.
    pub enabled: Option<bool>,
    /// How it works with others.
    pub mode: Option<InverterMode>,
    /// Whether load sensing is enabled.
    pub load_sense: Option<bool>,
    /// The load sensing threshold in watts.
    pub load_sense_threshold: Option<f64>,
    /// The load sensing interval in seconds.
    pub load_sense_interval: Option<f64>,
}

/// PGN 127512: how an automatic generator start is set.
#[derive(Debug, Clone, PartialEq)]
pub struct AgsConfiguration {
    /// The instance.
    pub instance: Option<u8>,
    /// The instance of the generator.
    pub generator_instance: Option<u8>,
    /// The mode.
    pub mode: Option<AgsMode>,
}

/// PGN 127513: what a battery is.
#[derive(Debug, Clone, PartialEq)]
pub struct BatteryConfiguration {
    /// The battery instance.
    pub instance: Option<u8>,
    /// Its construction.
    pub battery_type: Option<BatteryType>,
    /// Whether it may be equalized.
    pub supports_equalization: Option<bool>,
    /// Its nominal voltage in volts.
    pub nominal_voltage: Option<f64>,
    /// Its chemistry.
    pub chemistry: Option<BatteryChemistry>,
    /// Its capacity in coulombs.
    pub capacity: Option<f64>,
    /// The temperature coefficient as a ratio, signed as sent (SPEC-0055 Decision 3).
    pub temperature_coefficient: Option<f64>,
    /// The Peukert exponent.
    pub peukert_exponent: Option<f64>,
    /// The charge efficiency as a ratio in [0, 1].
    pub charge_efficiency: Option<f64>,
}

/// PGN 127514: what an automatic generator start and its generator are doing.
#[derive(Debug, Clone, PartialEq)]
pub struct AgsStatus {
    /// The instance.
    pub instance: Option<u8>,
    /// The instance of the generator.
    pub generator_instance: Option<u8>,
    /// The state of the start logic.
    pub state: Option<AgsOperatingState>,
    /// What the generator is doing.
    pub generator: Option<GeneratorState>,
    /// Why it was started.
    pub on_reason: Option<GeneratorOnReason>,
    /// Why it was stopped.
    pub off_reason: Option<GeneratorOffReason>,
}

/// The volts of a code of `BATTERY_VOLTAGE`.
fn nominal_volts(code: u64) -> Option<f64> {
    [6.0, 12.0, 24.0, 32.0, 36.0, 42.0, 48.0]
        .get(usize::try_from(code).ok()?)
        .copied()
}

fn lookup<T>(sent: Option<Named>, from: fn(u64) -> Option<T>) -> Option<T> {
    sent.and_then(|s| from(s.code))
}

/// An off or on setting; the codes for "reserved" and "leave as it is" say neither.
fn switched_on(sent: Option<Named>) -> Option<bool> {
    match sent?.code {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

/// The typed value of a charger, inverter or generator start message. The rules have judged it (SPEC-0140).
pub(super) fn typed(message: &Message) -> Option<Typed> {
    Some(match message {
        Message::ChargerStatus(m) => Typed::ChargerStatus(ChargerStatus {
            instance: small(m.instance),
            battery_instance: small(m.battery_instance),
            state: lookup(m.operating_state, ChargerState::from_code),
            mode: lookup(m.charge_mode, ChargerMode::from_code),
            enabled: m.enabled,
            equalization_pending: m.equalization_pending,
            equalization_time_remaining: m.equalization_time_remaining,
        }),
        Message::InverterStatus(m) => Typed::InverterStatus(InverterStatus {
            instance: small(m.instance),
            ac_instance: small(m.ac_instance),
            dc_instance: small(m.dc_instance),
            state: lookup(m.operating_state, InverterState::from_code),
            enabled: m.inverter_enable,
        }),
        Message::ChargerConfigurationStatus(m) => {
            Typed::ChargerConfiguration(ChargerConfiguration {
                instance: small(m.instance),
                battery_instance: small(m.battery_instance),
                enabled: switched_on(m.charger_enable_disable),
                charge_current_limit: m.charge_current_limit,
                algorithm: lookup(m.charging_algorithm, ChargingAlgorithm::from_code),
                mode: lookup(m.charger_mode, ChargerMode::from_code),
                temperature: lookup(m.estimated_temperature, DeviceTemperature::from_code),
                equalize_once: switched_on(m.equalize_one_time_enable_disable),
                overcharge: switched_on(m.over_charge_enable_disable),
                equalize_time: m.equalize_time,
            })
        }
        Message::InverterConfigurationStatus(m) => {
            Typed::InverterConfiguration(InverterConfiguration {
                instance: small(m.instance),
                ac_instance: small(m.ac_instance),
                dc_instance: small(m.dc_instance),
                enabled: switched_on(m.inverter_enable_disable),
                mode: lookup(m.inverter_mode, InverterMode::from_code),
                load_sense: switched_on(m.load_sense_enable_disable),
                load_sense_threshold: m.load_sense_power_threshold,
                load_sense_interval: m.load_sense_interval,
            })
        }
        Message::AgsConfigurationStatus(m) => Typed::AgsConfiguration(AgsConfiguration {
            instance: small(m.instance),
            generator_instance: small(m.generator_instance),
            mode: lookup(m.ags_mode, AgsMode::from_code),
        }),
        Message::BatteryConfigurationStatus(m) => {
            Typed::BatteryConfiguration(BatteryConfiguration {
                instance: small(m.instance),
                battery_type: lookup(m.battery_type, BatteryType::from_code),
                supports_equalization: m.supports_equalization,
                nominal_voltage: lookup(m.nominal_voltage, nominal_volts),
                chemistry: lookup(m.chemistry, BatteryChemistry::from_code),
                capacity: m.capacity,
                temperature_coefficient: m.temperature_coefficient,
                peukert_exponent: m.peukert_exponent,
                charge_efficiency: m.charge_efficiency_factor,
            })
        }
        Message::AgsStatus(m) => Typed::AgsStatus(AgsStatus {
            instance: small(m.instance),
            generator_instance: small(m.generator_instance),
            state: lookup(m.ags_operating_state, AgsOperatingState::from_code),
            generator: lookup(m.generator_state, GeneratorState::from_code),
            on_reason: lookup(m.generator_on_reason, GeneratorOnReason::from_code),
            off_reason: lookup(m.generator_off_reason, GeneratorOffReason::from_code),
        }),
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
