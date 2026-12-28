//! Reading S-57 ENC files (SPEC-0185). Both operations take bytes and do no I/O.

mod catalogue;
mod iso8211;

#[cfg(test)]
mod tests;

pub use catalogue::{CatalogueEntry, read_catalogue};

/// The most bytes of one file. Appendix B.1 allows 5 MB.
pub const MAX_BYTES: usize = 32 * 1024 * 1024;

/// Why a file is not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// It is over [`MAX_BYTES`].
    TooLarge,
    /// Its structure is damaged.
    Damaged {
        /// The record at fault, counted from 0 (the data descriptive record), if there is one.
        record: Option<usize>,
        /// What is wrong with it.
        damage: Damage,
    },
}

/// What is wrong with a damaged file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Damage {
    /// A record does not fit its leader or directory.
    Record,
    /// A field does not hold what it should.
    Field,
    /// A mandatory record is not there.
    MissingRecord,
}
