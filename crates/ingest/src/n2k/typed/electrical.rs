//! Typed values of AC and DC power (SPEC-0052).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. These are values read from the bus: nothing is switched and nothing raises an alarm.

use super::gnss::{at, byte, lookup};
use super::power::instance;
use super::{Decoded, number};
use crate::n2k::pgn::Value;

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
fn value_at(d: &Decoded<'_>, id: &str, n: usize) -> Option<f64> {
    match at(d, id, n) {
        Some(Value::Number(v)) => Some(*v),
        _ => None,
    }
}

/// A field of one repetition as a lookup.
fn lookup_at<T>(d: &Decoded<'_>, id: &str, n: usize, from: fn(u64) -> Option<T>) -> Option<T> {
    match at(d, id, n) {
        Some(Value::Code(c)) => from(*c),
        _ => None,
    }
}

/// A power factor: from -1 to 1 (SPEC-0052 Decision 3).
fn power_factor(d: &Decoded<'_>, n: usize) -> Option<f64> {
    value_at(d, "powerFactor", n).filter(|p| (-1.0..=1.0).contains(p))
}

/// How many lines `pgn::decode` returned.
fn line_total(d: &Decoded<'_>) -> usize {
    d.fields.iter().filter(|f| f.info.id == "line").count()
}

pub(super) fn ac_input(d: &Decoded<'_>) -> AcInputStatus {
    AcInputStatus {
        instance: instance(d),
        line_count: byte(d, "numberOfLines"),
        lines: (0..line_total(d))
            .map(|n| AcInputLine {
                line: lookup_at(d, "line", n, AcLine::from_code),
                acceptability: lookup_at(d, "acceptability", n, Acceptability::from_code),
                voltage: value_at(d, "voltage", n),
                current: value_at(d, "current", n),
                frequency: value_at(d, "frequency", n),
                breaker_size: value_at(d, "breakerSize", n),
                real_power: value_at(d, "realPower", n),
                reactive_power: value_at(d, "reactivePower", n),
                power_factor: power_factor(d, n),
            })
            .collect(),
    }
}

pub(super) fn ac_output(d: &Decoded<'_>) -> AcOutputStatus {
    AcOutputStatus {
        instance: instance(d),
        line_count: byte(d, "numberOfLines"),
        lines: (0..line_total(d))
            .map(|n| AcOutputLine {
                line: lookup_at(d, "line", n, AcLine::from_code),
                waveform: lookup_at(d, "waveform", n, Waveform::from_code),
                voltage: value_at(d, "voltage", n),
                current: value_at(d, "current", n),
                frequency: value_at(d, "frequency", n),
                breaker_size: value_at(d, "breakerSize", n),
                real_power: value_at(d, "realPower", n),
                reactive_power: value_at(d, "reactivePower", n),
                power_factor: power_factor(d, n),
            })
            .collect(),
    }
}

pub(super) fn ac_power(d: &Decoded<'_>, phase: AcPhase) -> AcPower {
    AcPower {
        phase,
        sid: byte(d, "sid"),
        connection: byte(d, "connectionNumber"),
        rms_current: number(d, "acRmsCurrent"),
        power: number(d, "power"),
    }
}

pub(super) fn ac_voltage(d: &Decoded<'_>, phase: AcPhase) -> AcVoltage {
    AcVoltage {
        phase,
        sid: byte(d, "sid"),
        connection: byte(d, "connectionNumber"),
        line_to_neutral: number(d, "acVoltageLineToNeutral"),
        line_to_line: number(d, "acVoltageLineToLine"),
        frequency: number(d, "frequency"),
    }
}

pub(super) fn converter_status(d: &Decoded<'_>) -> ConverterStatus {
    let condition = |id: &str| lookup(d, id, ConverterCondition::from_code);
    ConverterStatus {
        sid: byte(d, "sid"),
        connection: byte(d, "connectionNumber"),
        state: lookup(d, "operatingState", ConverterState::from_code),
        temperature: condition("temperatureState"),
        overload: condition("overloadState"),
        low_dc_voltage: condition("lowDcVoltageState"),
        ripple: condition("rippleState"),
    }
}

pub(super) fn dc_voltage_current(d: &Decoded<'_>) -> DcVoltageCurrent {
    DcVoltageCurrent {
        sid: byte(d, "sid"),
        connection: byte(d, "connectionNumber"),
        voltage: number(d, "dcVoltage"),
        current: number(d, "dcCurrent"),
    }
}

#[cfg(test)]
mod tests;
