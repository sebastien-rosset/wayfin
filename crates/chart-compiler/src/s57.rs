//! Reading S-57 ENC files (SPEC-0185). Both operations take bytes and do no I/O.

mod catalogue;
mod cell;
mod codes;
mod convert;
pub(crate) mod crc;
mod derived;
pub(crate) mod iso8211;
pub(crate) mod subfields;

#[cfg(test)]
pub(crate) mod tests;

pub use catalogue::{CatalogueEntry, read_catalogue};
pub(crate) use cell::{Identity, identity, issued};
pub use cell::{Read, Update, Warning, read_cell};

/// The most bytes of one file. Appendix B.1 allows 5 MB.
pub const MAX_BYTES: usize = 32 * 1024 * 1024;

/// Why a file is not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// It is over [`MAX_BYTES`].
    TooLarge,
    /// Its checksum is not the catalogue's.
    Checksum,
    /// The producer has withdrawn the cell.
    Cancelled,
    /// It is whole, but not something this reader reads.
    Unsupported(Unsupported),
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
    /// The records are not as many as the header declares.
    Counts,
    /// Two records have the same name.
    DuplicateName,
    /// A pointer is to a record that is not there, or to one of the wrong kind.
    Pointer,
    /// An edge lacks an end node.
    EndNode,
    /// An area's ring does not close, or it has a second outer ring, or a line is not connected.
    Ring,
    /// A feature names an edge or a sounding record twice.
    Repeated,
    /// A coordinate is out of range.
    Coordinate,
    /// A multiplication factor is zero.
    Factor,
    /// An update changes a record that is not there.
    Target,
    /// An update's record version is not the next one.
    Version,
    /// An update's control field does not fit what it changes.
    Control,
}

/// What is read by another reader, or by none yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unsupported {
    /// An edition of S-57 other than 3.1.
    Edition,
    /// A product other than an ENC.
    Product,
    /// An update (revision) file.
    Revision,
    /// A horizontal datum other than WGS84.
    Datum,
    /// Units other than metres and degrees.
    Units,
    /// A curve interpolation other than linear, geodesic or loxodromic (S-101).
    Interpolation,
}
