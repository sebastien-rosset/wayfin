//! GNSS signals: what the signal id of a GSV means (NMEA 4.10 and later).
//!
//! Spec: `specs/0032-nmea0183-gsv-signal-id.md`. Pure: no I/O, never panics. The meaning of an id
//! depends on the constellation, which the talker names; the table is data (`SIGNALS`).

use super::parse::Talker;

/// A satellite navigation system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Constellation {
    /// GPS, and SBAS, which shares its table.
    Gps,
    /// GLONASS.
    Glonass,
    /// Galileo.
    Galileo,
    /// BeiDou.
    Beidou,
    /// QZSS.
    Qzss,
    /// NavIC (IRNSS).
    Navic,
}

impl Constellation {
    /// The system a talker stands for, or `None` for any other talker (a combined `GN` included).
    pub fn from_talker(_talker: Talker) -> Option<Self> {
        None
    }
}

/// A signal of a system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Signal {
    /// The system.
    pub constellation: Constellation,
    /// The id, 0 to 15.
    pub id: u8,
    /// The signal's name, or `None` for an id that the table reserves.
    pub name: Option<&'static str>,
}

/// One row of the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    /// The system.
    pub constellation: Constellation,
    /// The id.
    pub id: u8,
    /// The signal's name.
    pub name: &'static str,
    /// Whether more than one manufacturer's public manual agrees on this row (SPEC-0032, Decision 4).
    pub confirmed: bool,
}

/// The table of signal ids.
pub const SIGNALS: &[Row] = &[];

/// The signal that a talker's id text means: one upper-case hexadecimal digit, on a talker that
/// names a system. `None` otherwise.
pub fn signal(_talker: Talker, _id: &str) -> Option<Signal> {
    None
}

#[cfg(test)]
mod tests;
