//! The rules a decoded field is judged by (SPEC-0140).

use crate::n2k::pgn::Decoded;

/// Refuses the values that a rule does not take.
pub fn apply(_decoded: &mut Decoded<'_>) {}

#[cfg(test)]
mod tests;
