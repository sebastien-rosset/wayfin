//! The data of the DSE expansion sets other than the enhanced position (SPEC-0089).
//!
//! ITU-R M.821-1 gives each set as two-digit symbols; the NMEA field holds their digits. Only data
//! of exactly the right number of digits is read, and the data stays as sent.

use super::{DataSet, all_digits, digits};
use crate::nmea0183::parse::KNOT;

/// Where a position came from (M.821-1, Table 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PositionSource {
    /// 00: the current position data is invalid.
    Invalid,
    /// 01.
    DifferentialGps,
    /// 02: uncorrected.
    Gps,
    /// 03.
    DifferentialLoranC,
    /// 04: uncorrected.
    LoranC,
    /// 05.
    Glonass,
    /// 06: a radar fix.
    Radar,
    /// 07.
    Decca,
    /// 08.
    OtherSource,
    /// Any other number.
    Code(u8),
}

/// The datum of a position (M.821-1, Table 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Datum {
    /// 00.
    Wgs84,
    /// 01.
    Wgs72,
    /// 02.
    Other,
    /// Any other number.
    Code(u8),
}

/// A horizontal dilution of precision.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hdop {
    /// The value.
    pub value: f64,
    /// True for 9.9, which stands for that or more.
    pub or_more: bool,
}

/// What a data set says.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ExpansionValue {
    /// Code 01.
    PositionSource {
        /// Where the position came from.
        source: PositionSource,
        /// Its dilution of precision; `None` when the radio gives none.
        hdop: Option<Hdop>,
        /// Its datum.
        datum: Datum,
    },
    /// Code 02: speed over ground, metres per second.
    Speed(f64),
    /// Code 06.
    PersonsOnBoard(u16),
}

impl DataSet {
    /// The value of the data, for codes 01, 02 and 06 with the right number of digits.
    pub fn value(&self) -> Option<ExpansionValue> {
        let data = self.data.as_deref()?;
        let length = match self.code? {
            1 => 6,
            2 | 6 => 4,
            _ => return None,
        };
        if data.len() != length || !all_digits(data) {
            return None;
        }
        Some(match self.code? {
            1 => ExpansionValue::PositionSource {
                source: PositionSource::from_code(u8::try_from(digits(data, 0..2)?).ok()?),
                hdop: hdop(digits(data, 2..4)?),
                datum: Datum::from_code(u8::try_from(digits(data, 4..6)?).ok()?),
            },
            2 => ExpansionValue::Speed(f64::from(digits(data, 0..4)?) * KNOT / 10.0),
            _ => ExpansionValue::PersonsOnBoard(digits(data, 0..4)?),
        })
    }
}

fn hdop(tenths: u16) -> Option<Hdop> {
    (tenths != 0).then(|| Hdop {
        value: f64::from(tenths) / 10.0,
        or_more: tenths == 99,
    })
}

impl PositionSource {
    fn from_code(code: u8) -> Self {
        match code {
            0 => Self::Invalid,
            1 => Self::DifferentialGps,
            2 => Self::Gps,
            3 => Self::DifferentialLoranC,
            4 => Self::LoranC,
            5 => Self::Glonass,
            6 => Self::Radar,
            7 => Self::Decca,
            8 => Self::OtherSource,
            other => Self::Code(other),
        }
    }
}

impl Datum {
    fn from_code(code: u8) -> Self {
        match code {
            0 => Self::Wgs84,
            1 => Self::Wgs72,
            2 => Self::Other,
            other => Self::Code(other),
        }
    }
}

#[cfg(test)]
mod tests;
