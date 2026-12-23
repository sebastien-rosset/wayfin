//! The text forms of the Linux `candump` tool: one CAN frame per line (SPEC-0087).

use std::time::Duration;

use super::Frame;
use super::gateway::{Direction, LineError};

/// The longest interface name, as the kernel allows.
pub const MAX_INTERFACE_LEN: usize = 15;

/// One frame of a recording.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CandumpFrame<'a> {
    /// The line's time stamp, if it has one: since 1970, since the start or since the line before.
    pub time: Option<Duration>,
    /// The interface it was seen on; the old console form names none.
    pub interface: Option<&'a str>,
    /// Transmitted only where the line says so.
    pub direction: Direction,
    /// The frame.
    pub frame: Frame,
}

/// A line that is no fault of the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandumpLine<'a> {
    /// An NMEA 2000 frame.
    Frame(CandumpFrame<'a>),
    /// A comment, a header, or a frame that is not NMEA 2000.
    Other,
}

/// Reads one line of any `candump` form (SPEC-0087, criteria 1 to 5).
pub fn parse_candump(line: &str) -> Result<CandumpLine<'_>, LineError> {
    let _ = line;
    Err(LineError::NotThisFormat)
}

/// One line of the log form, without a line end; `None` when `interface` cannot be written
/// (SPEC-0087, criteria 10 and 11).
pub fn write_line(time: Duration, interface: &str, frame: &Frame) -> Option<String> {
    let _ = (time, interface, frame);
    None
}

#[cfg(test)]
mod tests;
