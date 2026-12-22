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
    pub fn from_talker(talker: Talker) -> Option<Self> {
        match talker.as_str() {
            "GP" => Some(Self::Gps),
            "GL" => Some(Self::Glonass),
            "GA" => Some(Self::Galileo),
            "GB" | "BD" => Some(Self::Beidou),
            "GQ" => Some(Self::Qzss),
            "GI" => Some(Self::Navic),
            _ => None,
        }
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
const fn row(constellation: Constellation, id: u8, name: &'static str, confirmed: bool) -> Row {
    Row {
        constellation,
        id,
        name,
        confirmed,
    }
}

/// The table of signal ids (SPEC-0032). One manufacturer's table covers every row; the rows that a
/// second public manual agrees on are marked `confirmed`.
pub const SIGNALS: &[Row] = &[
    row(Constellation::Gps, 0, "all signals", false),
    row(Constellation::Gps, 1, "L1 C/A", true),
    row(Constellation::Gps, 2, "L1 P(Y)", false),
    row(Constellation::Gps, 3, "L1 M", false),
    row(Constellation::Gps, 4, "L2 P(Y)", false),
    row(Constellation::Gps, 5, "L2C-M", false),
    row(Constellation::Gps, 6, "L2C-L", true),
    row(Constellation::Gps, 7, "L5-I", false),
    row(Constellation::Gps, 8, "L5-Q", false),
    row(Constellation::Glonass, 0, "all signals", false),
    row(Constellation::Glonass, 1, "L1 C/A", true),
    row(Constellation::Glonass, 2, "L1 P", false),
    row(Constellation::Glonass, 3, "L2 C/A", true),
    row(Constellation::Glonass, 4, "L2 P", false),
    row(Constellation::Galileo, 0, "all signals", false),
    row(Constellation::Galileo, 1, "E5a", false),
    row(Constellation::Galileo, 2, "E5b", true),
    row(Constellation::Galileo, 3, "E5a+b", false),
    row(Constellation::Galileo, 4, "E6-A", false),
    row(Constellation::Galileo, 5, "E6-BC", false),
    row(Constellation::Galileo, 6, "L1-A", false),
    row(Constellation::Galileo, 7, "L1-BC", true),
    row(Constellation::Beidou, 0, "all signals", false),
    row(Constellation::Beidou, 1, "B1I", true),
    row(Constellation::Beidou, 2, "B1Q", false),
    row(Constellation::Beidou, 3, "B1C", false),
    row(Constellation::Beidou, 4, "B1A", false),
    row(Constellation::Beidou, 5, "B2-a", false),
    row(Constellation::Beidou, 6, "B2-b", false),
    row(Constellation::Beidou, 7, "B2 a+b", false),
    row(Constellation::Beidou, 8, "B3I", false),
    row(Constellation::Beidou, 9, "B3Q", false),
    row(Constellation::Beidou, 10, "B3A", false),
    row(Constellation::Beidou, 11, "B2I", true),
    row(Constellation::Beidou, 12, "B2Q", false),
    row(Constellation::Qzss, 0, "all signals", false),
    row(Constellation::Qzss, 1, "L1 C/A", false),
    row(Constellation::Qzss, 2, "L1C (D)", false),
    row(Constellation::Qzss, 3, "L1C (P)", false),
    row(Constellation::Qzss, 4, "LIS", false),
    row(Constellation::Qzss, 5, "L2C-M", false),
    row(Constellation::Qzss, 6, "L2C-L", false),
    row(Constellation::Qzss, 7, "L5-I", false),
    row(Constellation::Qzss, 8, "L5-Q", false),
    row(Constellation::Qzss, 9, "L6D", false),
    row(Constellation::Qzss, 10, "L6E", false),
    row(Constellation::Navic, 0, "all signals", false),
    row(Constellation::Navic, 1, "L5-SPS", false),
    row(Constellation::Navic, 2, "S-SPS", false),
    row(Constellation::Navic, 3, "L5-RS", false),
    row(Constellation::Navic, 4, "S-RS", false),
    row(Constellation::Navic, 5, "L1-SPS", false),
];

/// The signal that a talker's id text means: one upper-case hexadecimal digit, on a talker that
/// names a system. `None` otherwise.
pub fn signal(talker: Talker, id: &str) -> Option<Signal> {
    let constellation = Constellation::from_talker(talker)?;
    let [digit] = id.as_bytes() else {
        return None;
    };
    let id = match digit {
        b'0'..=b'9' => digit - b'0',
        b'A'..=b'F' => digit - b'A' + 10,
        _ => return None,
    };
    let name = SIGNALS
        .iter()
        .find(|row| row.constellation == constellation && row.id == id)
        .map(|row| row.name);
    Some(Signal {
        constellation,
        id,
        name,
    })
}

#[cfg(test)]
mod tests;
