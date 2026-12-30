//! NMEA 0183 tag blocks: the `\c:...,s:...*hh\` metadata a multiplexer puts in front of a sentence.
//!
//! Spec: `specs/0014-nmea0183-tag-blocks-and-fragments.md`. Pure: no I/O, no clock, never panics.
//! [`split`] separates the block from the sentence and decodes it; the sentence is then validated and
//! parsed as any other (SPEC-0002, SPEC-0005).

use std::net::IpAddr;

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
    /// `a`: the address of the sender of a line, as a recording keeps it (SPEC-0095).
    pub address: Option<IpAddr>,
    /// Single-letter keys that neither 4.00 nor 4.10 defines, in the order they occur.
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
    /// A key that is neither one ASCII letter nor a 4.00 `<number>G<total>`.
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

/// Seconds and milliseconds meet here: 10^11 seconds is the year 5138, 10^11 milliseconds is 1973.
const MILLISECONDS_FROM: u64 = 100_000_000_000;
/// Most digits a `c` value may have.
const MAX_TIME_DIGITS: usize = 15;
/// Most characters a `d` or `t` value may have.
const MAX_SHORT_TEXT: usize = 15;

/// Splits a tag block off the front of a line and decodes it.
///
/// A line that does not start with a backslash has no block and comes back whole. Only a missing
/// closing backslash or a block that is too long is an error here, because without the closing
/// backslash the sentence cannot be found; any other fault is reported in [`Split::tag`] and the
/// sentence is still returned (SPEC-0014, Decision 2).
pub fn split(line: &str) -> Result<Split<'_>, TagError> {
    let Some(rest) = line.strip_prefix('\\') else {
        return Ok(Split {
            tag: None,
            sentence: line,
        });
    };
    let Some((block, sentence)) = rest.split_once('\\') else {
        return Err(TagError::Unterminated);
    };
    if block.len() > MAX_TAG_BLOCK_LEN {
        return Err(TagError::TooLong(block.len()));
    }
    Ok(Split {
        tag: Some(decode(block)),
        sentence,
    })
}

/// Decodes the text between the two backslashes: `entries*hh`.
fn decode(block: &str) -> Result<TagBlock, TagError> {
    if !block.is_ascii() {
        return Err(TagError::NonAscii);
    }
    let (content, digits) = block.rsplit_once('*').ok_or(TagError::MissingChecksum)?;
    if digits.len() != 2 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(TagError::InvalidChecksumDigits);
    }
    let transmitted =
        u8::from_str_radix(digits, 16).map_err(|_| TagError::InvalidChecksumDigits)?;
    let computed = super::checksum(content);
    if computed != transmitted {
        return Err(TagError::ChecksumMismatch {
            computed,
            transmitted,
        });
    }

    let mut tag = TagBlock::default();
    if content.is_empty() {
        return Ok(tag);
    }
    let mut seen: Vec<char> = Vec::new();
    for entry in content.split(',') {
        if entry.is_empty() {
            return Err(TagError::EmptyField);
        }
        let (key, value) = entry.split_once(':').ok_or(TagError::MissingColon)?;
        // NMEA 4.00 (IEC 62320-1) spells three of the entries differently.
        let mut iec_group = None;
        let key = if let Some((number, total)) = group_key(key) {
            iec_group = Some((number, total));
            'g'
        } else {
            match letter(key).ok_or(TagError::InvalidKey)? {
                'x' => 'n',
                'i' => 't',
                other => other,
            }
        };
        if seen.contains(&key) {
            return Err(TagError::DuplicateKey(key));
        }
        seen.push(key);
        let invalid = TagError::InvalidValue(key);
        match key {
            'c' => tag.time = time(value).map_err(|()| invalid)?,
            's' => tag.source = text(value, usize::MAX).map_err(|()| invalid)?,
            'd' => tag.destination = text(value, MAX_SHORT_TEXT).map_err(|()| invalid)?,
            't' => tag.text = text(value, MAX_SHORT_TEXT).map_err(|()| invalid)?,
            'n' => tag.line_count = positive(value).map_err(|()| invalid)?,
            'r' => tag.relative_time = positive(value).map_err(|()| invalid)?,
            'g' => {
                tag.group = match iec_group {
                    Some((number, total)) => Some(iec(number, total, value).map_err(|()| invalid)?),
                    None => group(value).map_err(|()| invalid)?,
                }
            }
            // Another program's `a` is nothing to us, and does not spoil the block.
            'a' => match value.parse() {
                Ok(address) => tag.address = Some(address),
                Err(_) => tag.unknown_keys.push('a'),
            },
            other => tag.unknown_keys.push(other),
        }
    }
    Ok(tag)
}

/// The key as a character, if it is exactly one ASCII letter.
fn letter(key: &str) -> Option<char> {
    let mut chars = key.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_alphabetic() => Some(c),
        _ => None,
    }
}

/// The two numbers of an IEC grouping key, `<number>G<total>`.
fn group_key(key: &str) -> Option<(&str, &str)> {
    let (number, total) = key.split_once('G')?;
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    (digits(number) && digits(total)).then_some((number, total))
}

/// The group of an IEC grouping entry, whose value is the group's identifier.
fn iec(number: &str, total: &str, id: &str) -> Result<TagGroup, ()> {
    let (number, total, id): (u32, u32, u32) = (unsigned(number)?, unsigned(total)?, unsigned(id)?);
    if number == 0 || number > total {
        return Err(());
    }
    Ok(TagGroup { number, total, id })
}

/// An unsigned decimal number: digits only, no sign, no space, no fraction.
fn unsigned<T: std::str::FromStr>(value: &str) -> Result<T, ()> {
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(());
    }
    value.parse().map_err(|_| ())
}

/// An empty value is absent; otherwise a number above zero.
fn positive<T: std::str::FromStr + PartialEq + Default>(value: &str) -> Result<Option<T>, ()> {
    if value.is_empty() {
        return Ok(None);
    }
    let number: T = unsigned(value)?;
    if number == T::default() {
        return Err(());
    }
    Ok(Some(number))
}

/// The `c` entry: seconds or milliseconds by size (SPEC-0014, Decision 5).
fn time(value: &str) -> Result<Option<TagTime>, ()> {
    if value.is_empty() {
        return Ok(None);
    }
    if value.len() > MAX_TIME_DIGITS {
        return Err(());
    }
    let number: u64 = unsigned(value)?;
    Ok(Some(if number < MILLISECONDS_FROM {
        TagTime::Seconds(number)
    } else {
        TagTime::Milliseconds(number)
    }))
}

/// Printable ASCII other than `*`, at most `max` characters; empty is absent.
fn text(value: &str, max: usize) -> Result<Option<String>, ()> {
    if value.is_empty() {
        return Ok(None);
    }
    let printable = value
        .bytes()
        .all(|b| (0x20..=0x7e).contains(&b) && b != b'*');
    if !printable || value.len() > max {
        return Err(());
    }
    Ok(Some(value.to_string()))
}

/// The `g` entry: `number-total-id`, with 1 <= number <= total.
fn group(value: &str) -> Result<Option<TagGroup>, ()> {
    if value.is_empty() {
        return Ok(None);
    }
    let mut parts = value.split('-');
    let (Some(number), Some(total), Some(id), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(());
    };
    let (number, total, id): (u32, u32, u32) = (unsigned(number)?, unsigned(total)?, unsigned(id)?);
    if number == 0 || number > total {
        return Err(());
    }
    Ok(Some(TagGroup { number, total, id }))
}

#[cfg(test)]
mod tests;
