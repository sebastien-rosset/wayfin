//! One received line to what the store is told (SPEC-0051). Pure: no I/O, no clock, never panics.

use crate::mapping::{Entry, Origin};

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
pub fn receive(_line: &[u8], _origin: &Origin) -> Result<Vec<Entry>, Rejection> {
    Err(Rejection::NoValues)
}

#[cfg(test)]
mod tests;
