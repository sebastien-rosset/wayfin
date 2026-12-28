//! A base cell, `.000`.

use chart::model::Cell;

use super::Refusal;

/// Something in a cell that was read around. The cell is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Warning {
    /// A typed attribute holds what it cannot. Its value is unknown.
    Unreadable {
        /// The record it is in.
        record: usize,
        /// The attribute's code.
        attribute: u16,
    },
    /// A link to a feature that the cell does not hold.
    LinkToNothing {
        /// The record the link is in.
        record: usize,
    },
    /// A link to an identifier that more than one feature has.
    LinkAmbiguous {
        /// The record the link is in.
        record: usize,
    },
}

/// A cell as read.
#[derive(Debug, Clone, PartialEq)]
pub struct Read {
    /// Its content.
    pub cell: Cell,
    /// What was read around.
    pub warnings: Vec<Warning>,
}

/// Reads a base cell. `checksum` is the catalogue's, if it has one.
pub fn read_cell(_bytes: &[u8], _checksum: Option<u32>) -> Result<Read, Refusal> {
    Err(Refusal::TooLarge)
}
