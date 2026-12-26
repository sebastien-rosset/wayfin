//! The time zone file (SPEC-0155): the rules of each zone and the map from a position to a zone.
//!
//! The file is read from bytes. There is no clock, network or file access here: the caller gives
//! the bytes, the position and the instant.

use geodesy::Position;

/// The file built into the program.
pub const BUILT_IN: &[u8] = include_bytes!("../data/zones.tzf");

/// The largest file that is read, as stored.
pub const MOST_BYTES: usize = 20 * 1024 * 1024;

/// The largest file that is read, unpacked.
pub const MOST_UNPACKED: usize = 64 * 1024 * 1024;

/// Why a file cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadError {
    /// Larger than [`MOST_BYTES`] as stored or [`MOST_UNPACKED`] unpacked.
    TooLarge,
    /// Not gzip, cut short, or its checksum is wrong.
    Damaged,
    /// Not a time zone file, or one of another format.
    Format,
    /// A part of it cannot be read.
    Content,
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::TooLarge => "too large for a time zone file",
            Self::Damaged => "damaged",
            Self::Format => "not a time zone file of this format",
            Self::Content => "its content cannot be read",
        })
    }
}

impl std::error::Error for ReadError {}

/// A time zone file that was read.
#[derive(Debug)]
pub struct ZoneFile {}

impl ZoneFile {
    /// Reads a file.
    pub fn read(_bytes: &[u8]) -> Result<Self, ReadError> {
        Err(ReadError::Format)
    }

    /// When the file was made, in seconds since 1970 UTC.
    #[must_use]
    pub fn made(&self) -> u64 {
        0
    }

    /// The release of the IANA time zone database its rules are from.
    #[must_use]
    pub fn rules_release(&self) -> &str {
        ""
    }

    /// The release of the zone map.
    #[must_use]
    pub fn map_release(&self) -> &str {
        ""
    }

    /// Whom the map is from and under which licence.
    #[must_use]
    pub fn attribution(&self) -> &str {
        ""
    }

    /// The name of the zone at a position: of a country on land and in its territorial waters,
    /// farther out the nautical zone by longitude.
    #[must_use]
    pub fn zone_at(&self, _position: Position) -> &str {
        ""
    }

    /// How far the clocks of a zone are ahead of UTC at an instant (seconds since 1970), in
    /// seconds; `None` for a name the file does not have.
    #[must_use]
    pub fn offset(&self, _zone: &str, _unix_seconds: i64) -> Option<i32> {
        None
    }
}
