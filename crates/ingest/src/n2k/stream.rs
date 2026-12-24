//! One gateway connection's lines to messages (SPEC-0025 criteria 9 to 13).

use std::time::Duration;

use super::candump::{CandumpLine, parse_candump};
use super::fast::{Counters, FastPacketAssembler, Limits, Reassembled};
use super::gateway::{
    ActisenseFrame, Direction, IkonvertLine, LineError, parse_actisense_ascii,
    parse_actisense_binary, parse_ikonvert, parse_yacht_devices_raw,
};
use super::{Frame, Message};

/// Which gateway's lines a connection carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GatewayFormat {
    /// Yacht Devices RAW: one CAN frame per line.
    YachtDevicesRaw,
    /// Actisense N2K ASCII: one message per line.
    ActisenseAscii,
    /// Digital Yacht iKonvert: one message per `!PDGY` sentence.
    Ikonvert,
    /// A `candump` recording: one CAN frame per line (SPEC-0087).
    Candump,
    /// Actisense binary: one frame per message or CAN frame, given without its marks (SPEC-0096,
    /// SPEC-0107).
    ActisenseBinary,
}

/// What the reader did with the lines it was given.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StreamCounters {
    /// Lines given.
    pub lines: u64,
    /// Messages returned.
    pub messages: u64,
    /// iKonvert status lines, and `candump` lines that are no NMEA 2000 frame.
    pub status: u64,
    /// Frames marked as transmitted.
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
    /// The one interface of a `candump` log that is read; all of them when there is none.
    interface: Option<String>,
}

impl GatewayReader {
    /// A reader; `is_fast` says whether a PGN is sent as a fast packet.
    pub fn new(format: GatewayFormat, limits: Limits, is_fast: fn(u32) -> bool) -> Self {
        Self {
            format,
            assembler: FastPacketAssembler::new(limits, is_fast),
            counters: StreamCounters::default(),
            interface: None,
        }
    }

    /// A reader of the frames of one interface of a `candump` log (SPEC-0087, criterion 14).
    #[must_use]
    pub fn with_interface(mut self, interface: &str) -> Self {
        self.interface = Some(interface.to_owned());
        self
    }

    /// Takes one line read at `at`; the message it completes, if any.
    pub fn line(&mut self, at: Duration, bytes: &[u8]) -> Option<Message> {
        self.counters.lines += 1;
        if self.format == GatewayFormat::ActisenseBinary {
            return self.binary(at, bytes);
        }
        let Ok(text) = std::str::from_utf8(bytes) else {
            self.counters.not_text += 1;
            return None;
        };
        let message = match self.format {
            // Read above, as it is not text.
            GatewayFormat::ActisenseBinary => None,
            GatewayFormat::YachtDevicesRaw => self.raw_frame(at, text),
            GatewayFormat::Candump => self.candump_frame(at, text),
            GatewayFormat::ActisenseAscii => {
                let parsed = parse_actisense_ascii(text);
                self.message(parsed)
            }
            GatewayFormat::Ikonvert => match parse_ikonvert(text) {
                Ok(IkonvertLine::Message(message)) => Some(message),
                Ok(IkonvertLine::Other) => {
                    self.counters.status += 1;
                    None
                }
                Err(error) => {
                    self.refused(error);
                    None
                }
            },
        };
        if message.is_some() {
            self.counters.messages += 1;
        }
        message
    }

    /// A binary frame of an Actisense gateway; `at` is the clock of the assembler.
    fn binary(&mut self, at: Duration, bytes: &[u8]) -> Option<Message> {
        let message = match parse_actisense_binary(bytes) {
            Ok(ActisenseFrame::Received(message)) => Some(message),
            Ok(ActisenseFrame::Raw(frame)) => self.frame(at, Direction::Received, None, frame),
            Ok(ActisenseFrame::Sent) => {
                self.counters.transmitted += 1;
                None
            }
            Ok(ActisenseFrame::Other) => {
                self.counters.status += 1;
                None
            }
            Err(error) => {
                self.refused(error);
                None
            }
        };
        if message.is_some() {
            self.counters.messages += 1;
        }
        message
    }

    /// A Yacht Devices line: a received frame goes to the assembler, whose clock is `at`.
    fn raw_frame(&mut self, at: Duration, text: &str) -> Option<Message> {
        let line = match parse_yacht_devices_raw(text) {
            Ok(line) => line,
            Err(error) => {
                self.refused(error);
                return None;
            }
        };
        self.frame(at, line.direction, Some(line.time), line.frame)
    }

    /// A `candump` line, read the same way (SPEC-0087, criterion 6).
    fn candump_frame(&mut self, at: Duration, text: &str) -> Option<Message> {
        match parse_candump(text) {
            Ok(CandumpLine::Frame(line))
                if self
                    .interface
                    .as_deref()
                    .is_some_and(|wanted| line.interface != Some(wanted)) =>
            {
                self.counters.status += 1;
                None
            }
            Ok(CandumpLine::Frame(line)) => self.frame(at, line.direction, line.time, line.frame),
            Ok(CandumpLine::Other) => {
                self.counters.status += 1;
                None
            }
            Err(error) => {
                self.refused(error);
                None
            }
        }
    }

    /// One frame of a line that had this time.
    fn frame(
        &mut self,
        at: Duration,
        direction: Direction,
        time: Option<Duration>,
        frame: Frame,
    ) -> Option<Message> {
        if direction == Direction::Transmitted {
            self.counters.transmitted += 1;
            return None;
        }
        match self.assembler.push(at, frame) {
            Reassembled::Message(mut message) => {
                message.time = time;
                Some(message)
            }
            Reassembled::Pending | Reassembled::Rejected(_) => None,
        }
    }

    /// A parsed message, or the reason it is not one.
    fn message(&mut self, parsed: Result<Message, LineError>) -> Option<Message> {
        match parsed {
            Ok(message) => Some(message),
            Err(error) => {
                self.refused(error);
                None
            }
        }
    }

    fn refused(&mut self, error: LineError) {
        match error {
            LineError::TooLong => self.counters.too_long += 1,
            LineError::NotThisFormat => self.counters.not_this_format += 1,
            LineError::Invalid => self.counters.invalid += 1,
        }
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
