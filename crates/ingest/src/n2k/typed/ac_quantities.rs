//! Typed AC quantities of a bus, of utility (shore) power and of a generator (SPEC-0127).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero.

use super::gnss::lookup;
use super::{Decoded, number};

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

pub(super) fn basic(d: &Decoded<'_>, pgn: u32) -> AcBasicQuantities {
    let (source, part) = about(pgn);
    AcBasicQuantities {
        source,
        part,
        line_to_line: number(d, "lineLineAcRmsVoltage"),
        line_to_neutral: number(d, "lineNeutralAcRmsVoltage"),
        frequency: number(d, "acFrequency"),
        current: number(d, "acRmsCurrent"),
    }
}

pub(super) fn real_power(d: &Decoded<'_>, pgn: u32) -> AcRealPower {
    let (source, part) = about(pgn);
    AcRealPower {
        source,
        part,
        real_power: number(d, "realPower"),
        apparent_power: number(d, "apparentPower"),
    }
}

pub(super) fn reactive_power(d: &Decoded<'_>, pgn: u32) -> AcReactivePower {
    let (source, part) = about(pgn);
    AcReactivePower {
        source,
        part,
        reactive_power: number(d, "reactivePower"),
        power_factor: number(d, "powerFactor").filter(|p| (-1.0..=1.0).contains(p)),
        direction: lookup(d, "powerFactorLagging", PowerFactorDirection::from_code),
    }
}

pub(super) fn energy(d: &Decoded<'_>, pgn: u32) -> AcEnergy {
    AcEnergy {
        source: about(pgn).0,
        exported: number(d, "totalEnergyExport"),
        imported: number(d, "totalEnergyImport"),
    }
}

#[cfg(test)]
mod tests;
