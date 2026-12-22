//! Which field of which NMEA 0183 sentence fills which path of the store (SPEC-0031).
//!
//! The mapping is the table [`ROWS`]: one row per sentence field. [`entries`] runs the rows of a
//! sentence and says what the store is told; [`store_config`] turns the same rows into the timeouts
//! and priorities of the store. Values are SI already (the decoders convert) and nothing here reads a
//! clock: the caller applies the entries at the time it received the line.

use std::sync::Arc;
use std::time::Duration;

use navcore::store::{Config, Key, Report, SourceId, Value};

use crate::nmea0183::parse::Sentence;

/// The connection a sentence came from, by the name the settings give it (`gps1`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Origin(Arc<str>);

impl Origin {
    /// An origin from the connection's name.
    pub fn new(name: &str) -> Self {
        Self(Arc::from(name))
    }

    /// The name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// One thing the store is told: whose value, who says so, and what.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// The own vessel and a path of the table.
    pub key: Key,
    /// `nmea0183:<connection>:<talker><type>`.
    pub source: SourceId,
    /// A value, or "alive, no valid data".
    pub report: Report,
}

/// What a row finds in a sentence.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Read {
    /// The field is empty, or the sentence does not speak of this path: nothing to say.
    Absent,
    /// The sentence is void, or its mode says the value is not a live one.
    NotLive,
    /// A live value.
    Value(Value),
}

/// One row of the table: a field of a sentence type and the path it fills.
#[derive(Debug, Clone, Copy)]
pub struct Row {
    /// The three-letter sentence type.
    pub sentence: &'static str,
    /// The field, in words.
    pub field: &'static str,
    /// The Signal K path.
    pub path: &'static str,
    /// How long a value of this path stays fresh.
    pub timeout: Duration,
    /// The place of this sentence among those that fill the path; 1 is preferred.
    pub rank: u8,
    read: fn(&Sentence) -> Read,
}

/// The table of SPEC-0031.
pub const ROWS: &[Row] = &[];

/// What the store is told for one sentence that arrived on `origin`: one entry per row of its type
/// whose field is present or not live. Empty for a sentence without rows.
pub fn entries(_sentence: &Sentence, _origin: &Origin) -> Vec<Entry> {
    Vec::new()
}

/// The store settings for these connections: the timeout of each path of the table and the order of
/// its sources by rank, then by connection in the order given. Sources of any talker are covered.
pub fn store_config(_origins: &[Origin]) -> Config {
    Config::new()
}

#[cfg(test)]
mod tests;
