//! The lines in which `chart-compiler compile --report` says what it did (SPEC-0198). The engine
//! reads them from the compiler's process.

#[cfg(test)]
mod tests;

use engine_api::{ChartImported, ChartOutcome};

use crate::model::{Behind, Staleness};

/// One line of a report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    /// A cell is done.
    Cell(ChartImported),
    /// Every cell is done.
    Done,
    /// The folder is not an exchange set that can be read.
    NotASet(String),
    /// The store cannot be used.
    Store(String),
}
