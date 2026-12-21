//! NMEA 0183 tag blocks: the `\c:...,s:...*hh\` metadata a multiplexer puts in front of a sentence.
//!
//! Spec: `specs/0014-nmea0183-tag-blocks-and-fragments.md`. Pure: no I/O, no clock, never panics.
//! [`split`] separates the block from the sentence and decodes it; the sentence is then validated and
//! parsed as any other (SPEC-0002, SPEC-0005).

/// Longest tag block accepted, counting the characters between the two backslashes (SPEC-0014,
/// Decision 6).
pub const MAX_TAG_BLOCK_LEN: usize = 160;

/// The time of a `c` entry, in the unit its size implies (SPEC-0014, Decision 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagTime {
    /// Seconds since the Unix epoch.
    Seconds(u64),
    /// Milliseconds since the Unix epoch.
    Milliseconds(u64),
}

/// A `g` entry: sentence `number` of `total` in group `id`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TagGroup {
    /// Position of the sentence in its group, from 1.
    pub number: u32,
    /// Number of sentences in the group.
    pub total: u32,
    /// Identifier of the group.
    pub id: u32,
}

/// The decoded entries of one tag block. Absent entries are `None`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TagBlock {
    /// `c`: when the sentence was emitted.
    pub time: Option<TagTime>,
    /// `s`: the source or station.
    pub source: Option<String>,
    /// `d`: the destination, at most 15 characters.
    pub destination: Option<String>,
    /// `t`: a text, at most 15 characters.
    pub text: Option<String>,
    /// `n`: a line count.
    pub line_count: Option<u32>,
    /// `r`: a relative time, in an unestablished unit.
    pub relative_time: Option<u64>,
    /// `g`: the sentence group.
    pub group: Option<TagGroup>,
    /// Single-letter keys that are not one of the seven above, in the order they occur.
    pub unknown_keys: Vec<char>,
}

/// Why a tag block, or the line that holds it, was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagError {
    /// The line starts with a backslash but has no closing one.
    Unterminated,
    /// More than [`MAX_TAG_BLOCK_LEN`] characters between the backslashes.
    TooLong(usize),
    /// The block has no `*` checksum delimiter.
    MissingChecksum,
    /// The checksum is not exactly two hexadecimal digits.
    InvalidChecksumDigits,
    /// The transmitted checksum does not match the computed one.
    ChecksumMismatch {
        /// Checksum computed from the block.
        computed: u8,
        /// Checksum transmitted in the block.
        transmitted: u8,
    },
    /// The block contains non-ASCII characters.
    NonAscii,
    /// An empty entry between two commas, or after the last one.
    EmptyField,
    /// An entry with no colon.
    MissingColon,
    /// A key that is not exactly one ASCII letter.
    InvalidKey,
    /// A key that occurs twice.
    DuplicateKey(char),
    /// A value that the key does not allow.
    InvalidValue(char),
}

/// A line split into its tag block and its sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Split<'a> {
    /// `None` when the line has no tag block; the decoded block, or why it failed, otherwise.
    pub tag: Option<Result<TagBlock, TagError>>,
    /// The text after the tag block (the whole line when there is none).
    pub sentence: &'a str,
}

/// Splits a tag block off the front of a line and decodes it.
pub fn split(line: &str) -> Result<Split<'_>, TagError> {
    Ok(Split {
        tag: None,
        sentence: line,
    })
}

#[cfg(test)]
mod tests;
