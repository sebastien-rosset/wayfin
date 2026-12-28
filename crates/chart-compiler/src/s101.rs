//! Reading S-101 base cells (SPEC-0201). The operation takes bytes and does no I/O.

use crate::s57::{Read, Refusal, Unsupported};

#[cfg(test)]
mod tests;

/// Reads a base cell. `checksum` is the catalogue's, if there is one.
///
/// # Errors
///
/// The cell is refused.
pub fn read_cell(_bytes: &[u8], _checksum: Option<u32>) -> Result<Read, Refusal> {
    Err(Refusal::Unsupported(Unsupported::Product))
}
