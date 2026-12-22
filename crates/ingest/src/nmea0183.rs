//! NMEA 0183 sentence framing and checksum validation.
//!
//! Spec: `specs/0002-nmea0183-checksum.md`. Tests in `nmea0183/tests.rs` were written first.

/// The standard's longest sentence: 80 characters, 82 with the line end (SPEC-0002). A longer one is
/// accepted up to [`MAX_SENTENCE_LEN`] and counted (SPEC-0029).
pub const STANDARD_SENTENCE_LEN: usize = 80;

/// Longest sentence accepted, excluding the trailing `<CR><LF>`.
///
/// The standard allows 80 characters (82 with the line end), and real senders exceed it, so the
/// limit is 256: more than twice the longest fully populated sentence of the table, and still a
/// bound a line assembler can buffer (SPEC-0002, Decision 1).
pub const MAX_SENTENCE_LEN: usize = 256;

/// Why a sentence was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SentenceError {
    /// The sentence does not start with `$` or `!`.
    MissingStart,
    /// The sentence has no `*` checksum delimiter.
    MissingChecksum,
    /// The checksum field is not exactly two hexadecimal digits.
    InvalidChecksumDigits,
    /// The transmitted checksum does not match the computed one.
    ChecksumMismatch {
        /// Checksum computed from the sentence body.
        computed: u8,
        /// Checksum transmitted in the sentence.
        transmitted: u8,
    },
    /// The sentence is longer than [`MAX_SENTENCE_LEN`].
    TooLong(usize),
    /// The sentence contains non-ASCII bytes.
    NonAscii,
}

/// XOR checksum of a sentence body (the characters between the start character and `*`).
pub fn checksum(body: &str) -> u8 {
    body.bytes().fold(0, |acc, b| acc ^ b)
}

/// Validates framing and checksum, and returns the sentence body on success.
///
/// Accepts `$` (parametric) and `!` (encapsulated, e.g. AIS) sentences, with or without a
/// trailing `<CR><LF>`. Checksum digits may be upper or lower case.
pub fn validate(sentence: &str) -> Result<&str, SentenceError> {
    if !sentence.is_ascii() {
        return Err(SentenceError::NonAscii);
    }
    let trimmed = sentence.trim_end_matches(['\r', '\n']);
    if trimmed.len() > MAX_SENTENCE_LEN {
        return Err(SentenceError::TooLong(trimmed.len()));
    }
    let rest = trimmed
        .strip_prefix('$')
        .or_else(|| trimmed.strip_prefix('!'))
        .ok_or(SentenceError::MissingStart)?;
    let (body, digits) = rest
        .rsplit_once('*')
        .ok_or(SentenceError::MissingChecksum)?;
    if digits.len() != 2 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(SentenceError::InvalidChecksumDigits);
    }
    let transmitted =
        u8::from_str_radix(digits, 16).map_err(|_| SentenceError::InvalidChecksumDigits)?;
    let computed = checksum(body);
    if computed != transmitted {
        return Err(SentenceError::ChecksumMismatch {
            computed,
            transmitted,
        });
    }
    Ok(body)
}

pub mod ais;
pub mod assemble;
pub mod dsc;
pub mod encode;
pub mod message;
pub mod parse;
pub mod signal;
pub mod tag;
pub mod transducer;

#[cfg(test)]
mod tests;
