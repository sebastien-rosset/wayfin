//! What an NMEA 2000 AIS message says about the station that sent it (SPEC-0072).

use super::Said;
use crate::n2k::Message;

/// Whether this PGN is an AIS message that fills targets.
pub fn is_ais(_pgn: u32) -> bool {
    false
}

/// What a message says; `None` when it has no MMSI or is no AIS message.
pub fn said_n2k(_message: &Message) -> Option<Said> {
    None
}

#[cfg(test)]
mod tests;
