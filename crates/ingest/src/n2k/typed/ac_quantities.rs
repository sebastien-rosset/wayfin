//! Typed AC quantities of a bus, of utility (shore) power and of a generator (SPEC-0127).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero.

use super::Typed;
use super::messages::{Message, Named};

/// Where the AC is measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcSource {
    /// The bus.
    Bus,
    /// Utility power, such as a shore connection.
    Utility,
    /// A generator.
    Generator,
}

/// Which part of the three phases a message is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcPart {
    /// Phase A.
    PhaseA,
    /// Phase B.
    PhaseB,
    /// Phase C.
    PhaseC,
    /// The average of the phases.
    Average,
    /// The sum of the phases.
    Total,
}

/// Whether the current leads or lags the voltage (the database's `POWER_FACTOR`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerFactorDirection {
    /// 0.
    Leading,
    /// 1.
    Lagging,
}

impl PowerFactorDirection {
    /// The value of a code; `None` for "error" and every code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        match code {
            0 => Some(Self::Leading),
            1 => Some(Self::Lagging),
            _ => None,
        }
    }
}

/// PGNs 65001 to 65004, 65008, 65011, 65014, 65017, 65021, 65024, 65027 and 65030.
#[derive(Debug, Clone, PartialEq)]
pub struct AcBasicQuantities {
    /// Where.
    pub source: AcSource,
    /// Which part.
    pub part: AcPart,
    /// RMS volts, line to line.
    pub line_to_line: Option<f64>,
    /// RMS volts, line to neutral.
    pub line_to_neutral: Option<f64>,
    /// Hertz.
    pub frequency: Option<f64>,
    /// RMS amperes; the bus does not send it.
    pub current: Option<f64>,
}

/// PGNs 65007, 65010, 65013, 65016, 65020, 65023, 65026 and 65029.
#[derive(Debug, Clone, PartialEq)]
pub struct AcRealPower {
    /// Where.
    pub source: AcSource,
    /// Which part.
    pub part: AcPart,
    /// Watts, signed as sent.
    pub real_power: Option<f64>,
    /// Volt-amperes, signed as sent.
    pub apparent_power: Option<f64>,
}

/// PGNs 65006, 65009, 65012, 65015, 65019, 65022, 65025 and 65028.
#[derive(Debug, Clone, PartialEq)]
pub struct AcReactivePower {
    /// Where.
    pub source: AcSource,
    /// Which part.
    pub part: AcPart,
    /// Reactive volt-amperes, signed as sent.
    pub reactive_power: Option<f64>,
    /// From -1 to 1.
    pub power_factor: Option<f64>,
    /// Leading or lagging.
    pub direction: Option<PowerFactorDirection>,
}

/// PGNs 65005 and 65018.
#[derive(Debug, Clone, PartialEq)]
pub struct AcEnergy {
    /// Where.
    pub source: AcSource,
    /// Joules sent out, in total.
    pub exported: Option<f64>,
    /// Joules taken in, in total.
    pub imported: Option<f64>,
}

/// The source and the part that a number from 65001 to 65030 is about.
fn about(pgn: u32) -> (AcSource, AcPart) {
    let source = match pgn {
        65001..=65004 => AcSource::Bus,
        65005..=65017 => AcSource::Utility,
        _ => AcSource::Generator,
    };
    let part = match pgn {
        65003 | 65012..=65014 | 65025..=65027 => AcPart::PhaseA,
        65002 | 65009..=65011 | 65022..=65024 => AcPart::PhaseB,
        65001 | 65006..=65008 | 65019..=65021 => AcPart::PhaseC,
        65004 | 65017 | 65030 => AcPart::Average,
        _ => AcPart::Total,
    };
    (source, part)
}

fn lookup<T>(sent: Option<Named>, from: fn(u64) -> Option<T>) -> Option<T> {
    sent.and_then(|s| from(s.code))
}

/// The typed value of an AC quantities message. The rules have judged it (SPEC-0140).
pub(super) fn typed(message: &Message, pgn: u32) -> Option<Typed> {
    let (source, part) = about(pgn);
    Some(match message {
        Message::Bus1PhaseCBasicAcQuantities(m) => Typed::AcBasicQuantities(AcBasicQuantities {
            source,
            part,
            line_to_line: m.line_line_ac_rms_voltage,
            line_to_neutral: m.line_neutral_ac_rms_voltage,
            frequency: m.ac_frequency,
            current: None,
        }),
        Message::Bus1PhaseBBasicAcQuantities(m) => Typed::AcBasicQuantities(AcBasicQuantities {
            source,
            part,
            line_to_line: m.line_line_ac_rms_voltage,
            line_to_neutral: m.line_neutral_ac_rms_voltage,
            frequency: m.ac_frequency,
            current: None,
        }),
        Message::Bus1PhaseABasicAcQuantities(m) => Typed::AcBasicQuantities(AcBasicQuantities {
            source,
            part,
            line_to_line: m.line_line_ac_rms_voltage,
            line_to_neutral: m.line_neutral_ac_rms_voltage,
            frequency: m.ac_frequency,
            current: None,
        }),
        Message::Bus1AverageBasicAcQuantities(m) => Typed::AcBasicQuantities(AcBasicQuantities {
            source,
            part,
            line_to_line: m.line_line_ac_rms_voltage,
            line_to_neutral: m.line_neutral_ac_rms_voltage,
            frequency: m.ac_frequency,
            current: None,
        }),
        Message::UtilityPhaseCBasicAcQuantities(m) => Typed::AcBasicQuantities(AcBasicQuantities {
            source,
            part,
            line_to_line: m.line_line_ac_rms_voltage,
            line_to_neutral: m.line_neutral_ac_rms_voltage,
            frequency: m.ac_frequency,
            current: m.ac_rms_current,
        }),
        Message::UtilityPhaseBBasicAcQuantities(m) => Typed::AcBasicQuantities(AcBasicQuantities {
            source,
            part,
            line_to_line: m.line_line_ac_rms_voltage,
            line_to_neutral: m.line_neutral_ac_rms_voltage,
            frequency: m.ac_frequency,
            current: m.ac_rms_current,
        }),
        Message::UtilityPhaseABasicAcQuantities(m) => Typed::AcBasicQuantities(AcBasicQuantities {
            source,
            part,
            line_to_line: m.line_line_ac_rms_voltage,
            line_to_neutral: m.line_neutral_ac_rms_voltage,
            frequency: m.ac_frequency,
            current: m.ac_rms_current,
        }),
        Message::UtilityAverageBasicAcQuantities(m) => {
            Typed::AcBasicQuantities(AcBasicQuantities {
                source,
                part,
                line_to_line: m.line_line_ac_rms_voltage,
                line_to_neutral: m.line_neutral_ac_rms_voltage,
                frequency: m.ac_frequency,
                current: m.ac_rms_current,
            })
        }
        Message::GeneratorPhaseCBasicAcQuantities(m) => {
            Typed::AcBasicQuantities(AcBasicQuantities {
                source,
                part,
                line_to_line: m.line_line_ac_rms_voltage,
                line_to_neutral: m.line_neutral_ac_rms_voltage,
                frequency: m.ac_frequency,
                current: m.ac_rms_current,
            })
        }
        Message::GeneratorPhaseBBasicAcQuantities(m) => {
            Typed::AcBasicQuantities(AcBasicQuantities {
                source,
                part,
                line_to_line: m.line_line_ac_rms_voltage,
                line_to_neutral: m.line_neutral_ac_rms_voltage,
                frequency: m.ac_frequency,
                current: m.ac_rms_current,
            })
        }
        Message::GeneratorPhaseABasicAcQuantities(m) => {
            Typed::AcBasicQuantities(AcBasicQuantities {
                source,
                part,
                line_to_line: m.line_line_ac_rms_voltage,
                line_to_neutral: m.line_neutral_ac_rms_voltage,
                frequency: m.ac_frequency,
                current: m.ac_rms_current,
            })
        }
        Message::GeneratorAverageBasicAcQuantities(m) => {
            Typed::AcBasicQuantities(AcBasicQuantities {
                source,
                part,
                line_to_line: m.line_line_ac_rms_voltage,
                line_to_neutral: m.line_neutral_ac_rms_voltage,
                frequency: m.ac_frequency,
                current: m.ac_rms_current,
            })
        }
        Message::UtilityPhaseCAcPower(m) => Typed::AcRealPower(AcRealPower {
            source,
            part,
            real_power: m.real_power,
            apparent_power: m.apparent_power,
        }),
        Message::UtilityPhaseBAcPower(m) => Typed::AcRealPower(AcRealPower {
            source,
            part,
            real_power: m.real_power,
            apparent_power: m.apparent_power,
        }),
        Message::UtilityPhaseAAcPower(m) => Typed::AcRealPower(AcRealPower {
            source,
            part,
            real_power: m.real_power,
            apparent_power: m.apparent_power,
        }),
        Message::UtilityTotalAcPower(m) => Typed::AcRealPower(AcRealPower {
            source,
            part,
            real_power: m.real_power,
            apparent_power: m.apparent_power,
        }),
        Message::GeneratorPhaseCAcPower(m) => Typed::AcRealPower(AcRealPower {
            source,
            part,
            real_power: m.real_power,
            apparent_power: m.apparent_power,
        }),
        Message::GeneratorPhaseBAcPower(m) => Typed::AcRealPower(AcRealPower {
            source,
            part,
            real_power: m.real_power,
            apparent_power: m.apparent_power,
        }),
        Message::GeneratorPhaseAAcPower(m) => Typed::AcRealPower(AcRealPower {
            source,
            part,
            real_power: m.real_power,
            apparent_power: m.apparent_power,
        }),
        Message::GeneratorTotalAcPower(m) => Typed::AcRealPower(AcRealPower {
            source,
            part,
            real_power: m.real_power,
            apparent_power: m.apparent_power,
        }),
        Message::UtilityPhaseCAcReactivePower(m) => Typed::AcReactivePower(AcReactivePower {
            source,
            part,
            reactive_power: m.reactive_power,
            power_factor: m.power_factor.filter(|p| (-1.0..=1.0).contains(p)),
            direction: lookup(m.power_factor_lagging, PowerFactorDirection::from_code),
        }),
        Message::UtilityPhaseBAcReactivePower(m) => Typed::AcReactivePower(AcReactivePower {
            source,
            part,
            reactive_power: m.reactive_power,
            power_factor: m.power_factor.filter(|p| (-1.0..=1.0).contains(p)),
            direction: lookup(m.power_factor_lagging, PowerFactorDirection::from_code),
        }),
        Message::UtilityPhaseAAcReactivePower(m) => Typed::AcReactivePower(AcReactivePower {
            source,
            part,
            reactive_power: m.reactive_power,
            power_factor: m.power_factor.filter(|p| (-1.0..=1.0).contains(p)),
            direction: lookup(m.power_factor_lagging, PowerFactorDirection::from_code),
        }),
        Message::UtilityTotalAcReactivePower(m) => Typed::AcReactivePower(AcReactivePower {
            source,
            part,
            reactive_power: m.reactive_power,
            power_factor: m.power_factor.filter(|p| (-1.0..=1.0).contains(p)),
            direction: lookup(m.power_factor_lagging, PowerFactorDirection::from_code),
        }),
        Message::GeneratorPhaseCAcReactivePower(m) => Typed::AcReactivePower(AcReactivePower {
            source,
            part,
            reactive_power: m.reactive_power,
            power_factor: m.power_factor.filter(|p| (-1.0..=1.0).contains(p)),
            direction: lookup(m.power_factor_lagging, PowerFactorDirection::from_code),
        }),
        Message::GeneratorPhaseBAcReactivePower(m) => Typed::AcReactivePower(AcReactivePower {
            source,
            part,
            reactive_power: m.reactive_power,
            power_factor: m.power_factor.filter(|p| (-1.0..=1.0).contains(p)),
            direction: lookup(m.power_factor_lagging, PowerFactorDirection::from_code),
        }),
        Message::GeneratorPhaseAAcReactivePower(m) => Typed::AcReactivePower(AcReactivePower {
            source,
            part,
            reactive_power: m.reactive_power,
            power_factor: m.power_factor.filter(|p| (-1.0..=1.0).contains(p)),
            direction: lookup(m.power_factor_lagging, PowerFactorDirection::from_code),
        }),
        Message::GeneratorTotalAcReactivePower(m) => Typed::AcReactivePower(AcReactivePower {
            source,
            part,
            reactive_power: m.reactive_power,
            power_factor: m.power_factor.filter(|p| (-1.0..=1.0).contains(p)),
            direction: lookup(m.power_factor_lagging, PowerFactorDirection::from_code),
        }),
        Message::UtilityTotalAcEnergy(m) => Typed::AcEnergy(AcEnergy {
            source,
            exported: m.total_energy_export,
            imported: m.total_energy_import,
        }),
        Message::GeneratorTotalAcEnergy(m) => Typed::AcEnergy(AcEnergy {
            source,
            exported: m.total_energy_export,
            imported: m.total_energy_import,
        }),
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
