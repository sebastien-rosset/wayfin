//! NMEA 2000 carried in NMEA 0183 sentences (SPEC-0094).

use super::gateway::LineError;
use super::{Frame, Message};

/// What a sentence carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wrapped {
    /// One received CAN frame.
    Frame(Frame),
    /// One whole message.
    Message(Message),
    /// A frame that the multiplexer sent, which is not news from the bus.
    Transmitted,
}

/// Reads a `$MXPGN` or `$PCDIN` sentence. `None` for any other line.
pub fn parse_wrapped(_line: &str) -> Option<Result<Wrapped, LineError>> {
    None
}

#[cfg(test)]
mod tests;
