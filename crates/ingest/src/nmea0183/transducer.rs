//! XDR groups as SI measurements, for the letters that two public sources agree on.
//!
//! Spec: `specs/0033-nmea0183-xdr-measurements.md`. Pure: no I/O, never panics. The table is
//! data (`ROWS`); a group that is not in it stays raw (SPEC-0017).

use super::parse::Transducer;

/// What a measurement is a measurement of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quantity {
    /// Kelvin.
    Temperature,
    /// Radians.
    Angle,
    /// Pascal.
    Pressure,
    /// A ratio from 0 to 1.
    RelativeHumidity,
}

/// What an angle is, when the sender's name says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Roll.
    Roll,
    /// Pitch.
    Pitch,
}

/// A group in SI units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measurement {
    /// What was measured.
    pub quantity: Quantity,
    /// The value in the SI unit of the quantity.
    pub value: f64,
    /// Roll or pitch, for an angle whose name says so.
    pub role: Option<Role>,
}

/// One (type, unit) pair of the table: SI value = value x `scale` + `offset`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Row {
    /// The type letter.
    pub kind: char,
    /// The unit letter, read with the type letter.
    pub unit: char,
    /// What it measures.
    pub quantity: Quantity,
    /// Factor to the SI unit.
    pub scale: f64,
    /// Added after scaling.
    pub offset: f64,
}

/// The table (SPEC-0033).
pub const ROWS: &[Row] = &[];

/// The measurement of a group, or `None` (SPEC-0033).
pub fn measure(_group: &Transducer) -> Option<Measurement> {
    None
}

#[cfg(test)]
mod tests;
