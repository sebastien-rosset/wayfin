//! What the user says a transducer of an XDR measures (SPEC-0075). Pure: no I/O, never panics.

use std::time::Duration;

use super::{Entry, Origin};
use crate::nmea0183::parse::Sentence;

/// The most assignments of one connection.
pub const MAX_ASSIGNED: usize = 64;

/// One transducer, by type and name, and the path the user gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assignment {
    kind: char,
    name: String,
    path: String,
    timeout: Duration,
}

impl Assignment {
    /// The assignment, if the path is one for the quantity of the type.
    pub fn new(_kind: char, _name: &str, _path: &str) -> Option<Self> {
        None
    }

    /// The type letter.
    pub fn kind(&self) -> char {
        self.kind
    }

    /// The name, which may be empty.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The path.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// How long a value of the path stays fresh.
    pub fn timeout(&self) -> Duration {
        self.timeout
    }
}

/// What the store is told for one sentence of a connection with these assignments.
pub fn entries(sentence: &Sentence, origin: &Origin, _assigned: &[Assignment]) -> Vec<Entry> {
    super::entries(sentence, origin)
}

#[cfg(test)]
mod tests;
