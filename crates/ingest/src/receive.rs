//! One received line to what the store is told (SPEC-0051). Pure: no I/O, no clock, never panics.

use std::time::Duration;

use crate::mapping::{Entry, Origin, entries};
use crate::n2k::stream::GatewayFormat;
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
pub struct Gateway;

impl Gateway {
    /// The receiver of one connection whose lines have this format.
    pub fn new(_origin: Origin, _format: GatewayFormat) -> Self {
        Self
    }

    /// The entries of one line read at `at`.
    pub fn receive(&mut self, _at: Duration, _line: &[u8]) -> Result<Vec<Entry>, Rejection> {
        Err(Rejection::Invalid)
    }
}

#[cfg(test)]
mod tests;
