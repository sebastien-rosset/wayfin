//! Compiling an exchange set into the chart store (SPEC-0187).

#[cfg(test)]
mod tests;

use std::path::Path;

use chart::model::Behind;
use database::chart::ChartError;

use crate::s57::{Refusal, Warning};

/// Why a cell of the set was not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// The reader refused it.
    Read(Refusal),
    /// Its base file is not there, or is not a file of the set.
    NoFile,
    /// The stored cell of its name is another agency's.
    OtherAgency,
}

/// What became of one cell of the set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// It is new to the store.
    Added,
    /// It took the place of the stored one.
    Replaced,
    /// The stored cell is newer.
    Older {
        /// Whether that one was marked behind for what this one says.
        marked: bool,
    },
    /// It is cancelled, and the stored cell was removed.
    Removed,
    /// It is cancelled, and there was nothing to remove: no cell, or one of a later edition.
    Cancelled,
    /// It was refused.
    Refused {
        /// Why.
        why: Why,
        /// Whether the stored cell was marked behind.
        marked: bool,
    },
    /// The set has updates of it and no base cell, so they cannot be applied.
    UpdatesOnly {
        /// Whether the stored cell was marked behind, as they are newer than it.
        marked: bool,
    },
}

/// One cell of the set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Its name.
    pub name: String,
    /// What became of it.
    pub outcome: Outcome,
    /// Set when what was read lacks an update.
    pub behind: Option<Behind>,
    /// What the reader warned of.
    pub warnings: Vec<Warning>,
}

/// What became of a set, one entry for each cell in the order of their names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// The cells.
    pub cells: Vec<Entry>,
}

impl Report {
    /// Whether any cell was refused or left behind.
    #[must_use]
    pub fn failed(&self) -> bool {
        false
    }
}

/// Why nothing, or not all, of a set was compiled.
#[derive(Debug)]
pub enum CompileError {
    /// The folder has no catalogue that can be read.
    NoCatalogue,
    /// The catalogue is refused.
    Catalogue(Refusal),
    /// The store did not take a cell.
    Store(ChartError),
}

/// Compiles the exchange set in `folder` into the chart store of the data directory `data`.
///
/// # Errors
///
/// There is no catalogue to read, or the store cannot be used. What was stored before an error
/// stays.
pub fn compile(_folder: &Path, _data: &Path) -> Result<Report, CompileError> {
    Err(CompileError::NoCatalogue)
}
