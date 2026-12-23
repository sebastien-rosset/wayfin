//! One received line to what the store is told (SPEC-0051). Pure: no I/O, no clock, never panics.

use std::time::Duration;

use navcore::store::Monotonic;

use crate::mapping::n2k::{Mapper, ROWS};
use crate::mapping::{Entry, Origin, entries};
use crate::n2k::fast::Limits;
use crate::n2k::pgn::is_fast;
use crate::n2k::stream::{GatewayFormat, GatewayReader};
use crate::nmea0183::parse::{Sentence, parse};
use crate::nmea0183::tag;

/// Why a line gave no entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rejection {
    /// The bytes are not UTF-8.
    NotText,
    /// The tag block is unterminated, the checksum is wrong or the sentence is malformed.
    Invalid,
    /// A well-formed sentence of a type that is not decoded.
    Unsupported,
    /// A decoded sentence that fills no path (no rows, or every field absent).
    NoValues,
}

/// The entries of one line that arrived on `origin`, never empty when `Ok`.
pub fn receive(line: &[u8], origin: &Origin) -> Result<Vec<Entry>, Rejection> {
    let text = std::str::from_utf8(line).map_err(|_| Rejection::NotText)?;
    let split = tag::split(text).map_err(|_| Rejection::Invalid)?;
    let sentence = parse(split.sentence).map_err(|_| Rejection::Invalid)?;
    if matches!(sentence, Sentence::Unsupported(_)) {
        return Err(Rejection::Unsupported);
    }
    let entries = entries(&sentence, origin);
    if entries.is_empty() {
        return Err(Rejection::NoValues);
    }
    Ok(entries)
}

/// The lines of one NMEA 2000 gateway connection (SPEC-0065).
#[derive(Debug)]
pub struct Gateway {
    reader: GatewayReader,
    mapper: Mapper,
}

impl Gateway {
    /// The receiver of one connection whose lines have this format.
    pub fn new(origin: Origin, format: GatewayFormat) -> Self {
        Self {
            reader: GatewayReader::new(format, Limits::default(), is_fast),
            mapper: Mapper::new(origin),
        }
    }

    /// The entries of one line read at `at`. Empty when the line completes no message.
    pub fn receive(&mut self, at: Duration, line: &[u8]) -> Result<Vec<Entry>, Rejection> {
        let before = self.reader.counters();
        let Some(message) = self.reader.line(at, line) else {
            let after = self.reader.counters();
            return if after.not_text > before.not_text {
                Err(Rejection::NotText)
            } else if (after.invalid, after.not_this_format, after.too_long)
                != (before.invalid, before.not_this_format, before.too_long)
            {
                Err(Rejection::Invalid)
            } else {
                Ok(Vec::new())
            };
        };
        if !ROWS.iter().any(|row| row.pgn == message.pgn) {
            return Err(Rejection::Unsupported);
        }
        let at = Monotonic::from_nanos(u64::try_from(at.as_nanos()).unwrap_or(u64::MAX));
        let entries = self.mapper.entries(&message, at);
        if entries.is_empty() {
            return Err(Rejection::NoValues);
        }
        Ok(entries)
    }
}

#[cfg(test)]
mod tests;
