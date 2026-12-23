//! Which field of which NMEA 2000 message fills which path of the store (SPEC-0063).
//!
//! The same shape as the NMEA 0183 table of the parent module: [`ROWS`] is the data, [`entries`] runs the
//! rows of a message. Nothing here reads a clock or does I/O, and nothing panics on any payload.

use std::collections::BTreeMap;
use std::time::Duration;

use navcore::store::Monotonic;

use super::{Entry, Origin, Read};
use crate::n2k::Message;
use crate::n2k::typed::Typed;

/// One row of the table: a field of a PGN and the path it fills.
#[derive(Debug, Clone, Copy)]
pub struct Row {
    /// The parameter group number.
    pub pgn: u32,
    /// The field, in words.
    pub field: &'static str,
    /// The Signal K path.
    pub path: &'static str,
    /// How long a value of this path stays fresh.
    pub timeout: Duration,
    /// The place of this message among the NMEA 2000 ones that fill the path; 1 is preferred.
    pub rank: u8,
    read: fn(&Typed) -> Read,
}

#[expect(dead_code, reason = "the rows come with the implementation")]
const fn row(
    pgn: u32,
    field: &'static str,
    path: &'static str,
    timeout_seconds: u64,
    rank: u8,
    read: fn(&Typed) -> Read,
) -> Row {
    Row {
        pgn,
        field,
        path,
        timeout: Duration::from_secs(timeout_seconds),
        rank,
        read,
    }
}

/// The table of SPEC-0063.
pub const ROWS: &[Row] = &[];

/// How long a GNSS device's "not live" method voids its other position messages.
#[expect(dead_code, reason = "used by the implementation")]
const NOT_LIVE_FOR: Duration = Duration::from_secs(10);

/// Maps the messages of one connection. It remembers which devices last said their fix is not live.
#[derive(Debug)]
#[expect(dead_code, reason = "used by the implementation")]
pub struct Mapper {
    origin: Origin,
    not_live: BTreeMap<u8, Monotonic>,
}

impl Mapper {
    /// A mapper for one connection.
    pub fn new(origin: Origin) -> Self {
        Self {
            origin,
            not_live: BTreeMap::new(),
        }
    }

    /// What the store is told for one message received at `at`.
    pub fn entries(&mut self, _message: &Message, _at: Monotonic) -> Vec<Entry> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests;
