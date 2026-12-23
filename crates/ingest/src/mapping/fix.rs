//! What a receiver says about itself in one sentence, held against its others (SPEC-0073).

use std::time::Duration;

use super::{Entry, Origin};
use crate::nmea0183::parse::Sentence;

/// How long a talker is held to what its last GGA said.
pub const HOLD: Duration = Duration::from_secs(30);

/// The most talkers remembered on a connection.
pub const MAX_TALKERS: usize = 32;

/// The most sources remembered on a connection.
pub const MAX_SOURCES: usize = 64;

/// Whether the receivers on one connection are measuring.
#[derive(Debug, Clone)]
pub struct Measuring {}

impl Measuring {
    /// The state of one connection, on which nothing was said yet.
    pub fn new(_origin: Origin) -> Self {
        Self {}
    }

    /// The entries of `sentence`, read at `at`, as the store is to be told them.
    pub fn apply(
        &mut self,
        _at: Duration,
        _sentence: &Sentence,
        entries: Vec<Entry>,
    ) -> Vec<Entry> {
        entries
    }

    /// How many talkers and sources are remembered.
    pub fn remembered(&self) -> (usize, usize) {
        (0, 0)
    }
}

#[cfg(test)]
mod tests;
