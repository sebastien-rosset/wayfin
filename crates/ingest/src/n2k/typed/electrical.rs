//! Typed values of AC and DC power (SPEC-0052).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. These are values read from the bus: nothing is switched and nothing raises an alarm.

use super::messages::{Message, Named};
use super::{Typed, small};

/// An AC line (the database's `AC_LINE` and `LINE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcLine {
    /// 0.
    Line1,
    /// 1.
    Line2,
    /// 2.
    Line3,
}

/// Whether an AC input can be used (the database's `ACCEPTABILITY`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acceptability {
    /// 0: the level is bad.
    BadLevel,
    /// 1: the frequency is bad.
    BadFrequency,
    /// 2: being qualified.
    BeingQualified,
    /// 3: good.
    Good,
}

/// The shape of an AC output (the database's `WAVEFORM`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Waveform {
    /// 0.
    SineWave,
    /// 1.
    ModifiedSineWave,
}

/// Which of three phases a message is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcPhase {
    /// PGN 127744 and 127747.
    A,
    /// PGN 127745 and 127748.
    B,
    /// PGN 127746 and 127749.
    C,
}

/// What a converter is doing (the database's `CONVERTER_STATE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConverterState {
    /// 0.
    Off,
    /// 1.
    LowPowerMode,
    /// 2.
    Fault,
    /// 3.
    Bulk,
    /// 4.
    Absorption,
    /// 5.
    Float,
    /// 6.
    Storage,
    /// 7.
    Equalize,
    /// 8.
    PassThrough,
    /// 9.
    Inverting,
    /// 10.
    Assisting,
}

/// A condition of a converter (the database's `GOOD_WARNING_ERROR`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConverterCondition {
    /// 0.
    Good,
    /// 1.
    Warning,
    /// 2.
    Error,
}

macro_rules! from_code {
    ($name:ident { $($code:literal => $variant:ident),+ }) => {
        impl $name {
            /// The value of a code of the database; `None` for a code that is not in the table.
            pub fn from_code(code: u64) -> Option<Self> {
                Some(match code {
                    $($code => Self::$variant,)+
                    _ => return None,
                })
            }
        }
    };
}

from_code!(AcLine { 0 => Line1, 1 => Line2, 2 => Line3 });
from_code!(Acceptability { 0 => BadLevel, 1 => BadFrequency, 2 => BeingQualified, 3 => Good });
from_code!(Waveform { 0 => SineWave, 1 => ModifiedSineWave });
from_code!(ConverterState {
    0 => Off, 1 => LowPowerMode, 2 => Fault, 3 => Bulk, 4 => Absorption, 5 => Float, 6 => Storage,
    7 => Equalize, 8 => PassThrough, 9 => Inverting, 10 => Assisting
});
from_code!(ConverterCondition { 0 => Good, 1 => Warning, 2 => Error });

/// One line of an AC input.
#[derive(Debug, Clone, PartialEq)]
pub struct AcInputLine {
    /// Which line.
    pub line: Option<AcLine>,
    /// Whether the input can be used.
    pub acceptability: Option<Acceptability>,
    /// Volts.
    pub voltage: Option<f64>,
    /// Amperes.
    pub current: Option<f64>,
    /// Hertz.
    pub frequency: Option<f64>,
    /// The breaker size in amperes.
    pub breaker_size: Option<f64>,
    /// Watts.
    pub real_power: Option<f64>,
    /// Reactive volt-amperes.
    pub reactive_power: Option<f64>,
    /// From -1 to 1.
    pub power_factor: Option<f64>,
}

/// One line of an AC output.
#[derive(Debug, Clone, PartialEq)]
pub struct AcOutputLine {
    /// Which line.
    pub line: Option<AcLine>,
    /// The shape of the wave.
    pub waveform: Option<Waveform>,
    /// Volts.
    pub voltage: Option<f64>,
    /// Amperes.
    pub current: Option<f64>,
    /// Hertz.
    pub frequency: Option<f64>,
    /// The breaker size in amperes.
    pub breaker_size: Option<f64>,
    /// Watts.
    pub real_power: Option<f64>,
    /// Reactive volt-amperes.
    pub reactive_power: Option<f64>,
    /// From -1 to 1.
    pub power_factor: Option<f64>,
}

/// PGN 127503: an AC input, such as shore power.
#[derive(Debug, Clone, PartialEq)]
pub struct AcInputStatus {
    /// The instance, as sent.
    pub instance: Option<u8>,
    /// How many lines the sender says follow.
    pub line_count: Option<u8>,
    /// The lines that are in the payload, in order.
    pub lines: Vec<AcInputLine>,
}

/// PGN 127504: an AC output, such as an inverter's.
#[derive(Debug, Clone, PartialEq)]
pub struct AcOutputStatus {
    /// The instance, as sent.
    pub instance: Option<u8>,
    /// How many lines the sender says follow.
    pub line_count: Option<u8>,
    /// The lines that are in the payload, in order.
    pub lines: Vec<AcOutputLine>,
}

/// PGN 127744 to 127746: the power and current of one phase.
#[derive(Debug, Clone, PartialEq)]
pub struct AcPower {
    /// Which phase.
    pub phase: AcPhase,
    /// The sequence id, as sent.
    pub sid: Option<u8>,
    /// The connection number, as sent.
    pub connection: Option<u8>,
    /// The RMS current in amperes.
    pub rms_current: Option<f64>,
    /// Watts, signed as sent (SPEC-0052 Decision 2).
    pub power: Option<f64>,
}

/// PGN 127747 to 127749: the voltage and frequency of one phase.
#[derive(Debug, Clone, PartialEq)]
pub struct AcVoltage {
    /// Which phase.
    pub phase: AcPhase,
    /// The sequence id, as sent.
    pub sid: Option<u8>,
    /// The connection number, as sent.
    pub connection: Option<u8>,
    /// Volts, line to neutral.
    pub line_to_neutral: Option<f64>,
    /// Volts, line to line.
    pub line_to_line: Option<f64>,
    /// Hertz.
    pub frequency: Option<f64>,
}

/// PGN 127750: the state of a converter.
#[derive(Debug, Clone, PartialEq)]
pub struct ConverterStatus {
    /// The sequence id, as sent.
    pub sid: Option<u8>,
    /// The connection number, as sent.
    pub connection: Option<u8>,
    /// What it is doing.
    pub state: Option<ConverterState>,
    /// Its temperature.
    pub temperature: Option<ConverterCondition>,
    /// Whether it is overloaded.
    pub overload: Option<ConverterCondition>,
    /// Whether the DC voltage is low.
    pub low_dc_voltage: Option<ConverterCondition>,
    /// The ripple.
    pub ripple: Option<ConverterCondition>,
}

/// PGN 127751: a DC voltage and current.
#[derive(Debug, Clone, PartialEq)]
pub struct DcVoltageCurrent {
    /// The sequence id, as sent.
    pub sid: Option<u8>,
    /// The connection number, as sent.
    pub connection: Option<u8>,
    /// Volts.
    pub voltage: Option<f64>,
    /// Amperes, signed as sent.
    pub current: Option<f64>,
}

/// A field of one repetition as a quantity.
fn lookup<T>(sent: Option<Named>, from: fn(u64) -> Option<T>) -> Option<T> {
    sent.and_then(|s| from(s.code))
}

/// The typed value of an AC, converter or DC message. The rules have judged it (SPEC-0140).
pub(super) fn typed(message: &Message) -> Option<Typed> {
    Some(match message {
        Message::AcInputStatus(m) => Typed::AcInputStatus(AcInputStatus {
            instance: small(m.instance),
            line_count: small(m.number_of_lines),
            lines: m
                .items
                .iter()
                .map(|i| AcInputLine {
                    line: lookup(i.line, AcLine::from_code),
                    acceptability: lookup(i.acceptability, Acceptability::from_code),
                    voltage: i.voltage,
                    current: i.current,
                    frequency: i.frequency,
                    breaker_size: i.breaker_size,
                    real_power: i.real_power,
                    reactive_power: i.reactive_power,
                    power_factor: i.power_factor,
                })
                .collect(),
        }),
        Message::AcOutputStatus(m) => Typed::AcOutputStatus(AcOutputStatus {
            instance: small(m.instance),
            line_count: small(m.number_of_lines),
            lines: m
                .items
                .iter()
                .map(|i| AcOutputLine {
                    line: lookup(i.line, AcLine::from_code),
                    waveform: lookup(i.waveform, Waveform::from_code),
                    voltage: i.voltage,
                    current: i.current,
                    frequency: i.frequency,
                    breaker_size: i.breaker_size,
                    real_power: i.real_power,
                    reactive_power: i.reactive_power,
                    power_factor: i.power_factor,
                })
                .collect(),
        }),
        Message::AcPowerCurrentPhaseA(m) => Typed::AcPower(AcPower {
            phase: AcPhase::A,
            sid: small(m.sid),
            connection: small(m.connection_number),
            rms_current: m.ac_rms_current,
            power: m.power,
        }),
        Message::AcVoltageFrequencyPhaseA(m) => Typed::AcVoltage(AcVoltage {
            phase: AcPhase::A,
            sid: small(m.sid),
            connection: small(m.connection_number),
            line_to_neutral: m.ac_voltage_line_to_neutral,
            line_to_line: m.ac_voltage_line_to_line,
            frequency: m.frequency,
        }),
        Message::AcPowerCurrentPhaseB(m) => Typed::AcPower(AcPower {
            phase: AcPhase::B,
            sid: small(m.sid),
            connection: small(m.connection_number),
            rms_current: m.ac_rms_current,
            power: m.power,
        }),
        Message::AcVoltageFrequencyPhaseB(m) => Typed::AcVoltage(AcVoltage {
            phase: AcPhase::B,
            sid: small(m.sid),
            connection: small(m.connection_number),
            line_to_neutral: m.ac_voltage_line_to_neutral,
            line_to_line: m.ac_voltage_line_to_line,
            frequency: m.frequency,
        }),
        Message::AcPowerCurrentPhaseC(m) => Typed::AcPower(AcPower {
            phase: AcPhase::C,
            sid: small(m.sid),
            connection: small(m.connection_number),
            rms_current: m.ac_rms_current,
            power: m.power,
        }),
        Message::AcVoltageFrequencyPhaseC(m) => Typed::AcVoltage(AcVoltage {
            phase: AcPhase::C,
            sid: small(m.sid),
            connection: small(m.connection_number),
            line_to_neutral: m.ac_voltage_line_to_neutral,
            line_to_line: m.ac_voltage_line_to_line,
            frequency: m.frequency,
        }),
        Message::ConverterStatus(m) => Typed::ConverterStatus(ConverterStatus {
            sid: small(m.sid),
            connection: small(m.connection_number),
            state: lookup(m.operating_state, ConverterState::from_code),
            temperature: lookup(m.temperature_state, ConverterCondition::from_code),
            overload: lookup(m.overload_state, ConverterCondition::from_code),
            low_dc_voltage: lookup(m.low_dc_voltage_state, ConverterCondition::from_code),
            ripple: lookup(m.ripple_state, ConverterCondition::from_code),
        }),
        Message::DcVoltageCurrent(m) => Typed::DcVoltageCurrent(DcVoltageCurrent {
            sid: small(m.sid),
            connection: small(m.connection_number),
            voltage: m.dc_voltage,
            current: m.dc_current,
        }),
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
