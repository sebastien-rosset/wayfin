//! The text lines of three gateways (SPEC-0024 criteria 13 to 16).

use std::time::Duration;

use super::{Frame, Message};

/// The longest line the parsers accept, as the framer's limit.
pub const MAX_LINE_LEN: usize = 512;

/// Why a line was not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineError {
    /// The line is longer than [`MAX_LINE_LEN`].
    TooLong,
    /// The line is not of this format.
    NotThisFormat,
    /// The line is of this format and a field is not valid.
    Invalid,
}

/// Whether a Yacht Devices line is a message received from the network or one the gateway sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// `R`: received from NMEA 2000.
    Received,
    /// `T`: sent to NMEA 2000.
    Transmitted,
}

/// A line of the Yacht Devices RAW format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawLine {
    /// The gateway's time stamp, as a time of day or since start (Decision 7).
    pub time: Duration,
    /// Received or transmitted.
    pub direction: Direction,
    /// The frame.
    pub frame: Frame,
}

/// A line of an iKonvert.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IkonvertLine {
    /// A message from the network.
    Message(Message),
    /// Any other `PDGY` sentence (status, acknowledgement, error).
    Other,
}

/// Reads a Yacht Devices RAW line (criterion 13).
pub fn parse_yacht_devices_raw(line: &str) -> Result<RawLine, LineError> {
    let _ = line;
    Err(LineError::Invalid)
}

/// Reads an Actisense N2K ASCII line (criterion 14).
pub fn parse_actisense_ascii(line: &str) -> Result<Message, LineError> {
    let _ = line;
    Err(LineError::Invalid)
}

/// Reads an iKonvert line (criterion 15).
pub fn parse_ikonvert(line: &str) -> Result<IkonvertLine, LineError> {
    let _ = line;
    Err(LineError::Invalid)
}

#[cfg(test)]
mod tests;
