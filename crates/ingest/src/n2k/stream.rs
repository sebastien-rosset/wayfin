//! One gateway connection's lines to messages (SPEC-0025 criteria 9 to 13).

use std::time::Duration;

use super::Message;
use super::fast::{Counters, FastPacketAssembler, Limits};

/// Which gateway's lines a connection carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GatewayFormat {
    /// Yacht Devices RAW: one CAN frame per line.
    YachtDevicesRaw,
    /// Actisense N2K ASCII: one message per line.
    ActisenseAscii,
    /// Digital Yacht iKonvert: one message per `!PDGY` sentence.
    Ikonvert,
}

/// What the reader did with the lines it was given.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StreamCounters {
    /// Lines given.
    pub lines: u64,
    /// Messages returned.
    pub messages: u64,
    /// iKonvert status lines.
    pub status: u64,
    /// Yacht Devices frames the gateway transmitted.
    pub transmitted: u64,
    /// Lines that were not UTF-8.
    pub not_text: u64,
    /// Lines of another format.
    pub not_this_format: u64,
    /// Lines longer than the limit.
    pub too_long: u64,
    /// Lines of this format with a bad field.
    pub invalid: u64,
}

/// Reads the lines of one connection.
#[derive(Debug)]
pub struct GatewayReader {
    format: GatewayFormat,
    assembler: FastPacketAssembler,
    counters: StreamCounters,
}

impl GatewayReader {
    /// A reader; `is_fast` says whether a PGN is sent as a fast packet.
    pub fn new(format: GatewayFormat, limits: Limits, is_fast: fn(u32) -> bool) -> Self {
        Self {
            format,
            assembler: FastPacketAssembler::new(limits, is_fast),
            counters: StreamCounters::default(),
        }
    }

    /// Takes one line read at `at`; the message it completes, if any.
    pub fn line(&mut self, at: Duration, bytes: &[u8]) -> Option<Message> {
        let _ = (at, bytes, self.format);
        None
    }

    /// What the reader has done.
    pub fn counters(&self) -> StreamCounters {
        self.counters
    }

    /// What the fast-packet assembler has done.
    pub fn assembler_counters(&self) -> Counters {
        self.assembler.counters()
    }

    /// How many fast-packet messages are open.
    pub fn open(&self) -> usize {
        self.assembler.open()
    }
}

#[cfg(test)]
mod tests;
