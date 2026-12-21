//! Encoders for the sentences a plotter says to an autopilot (SPEC-0022).

use super::parse::{Apb, Bod, Bwc, Bwr, Rmb, Talker, Wpl, Xte};

/// The longest sentence written, `$` to the checksum: 82 characters less `\r\n` (SPEC-0022, Decision 4).
pub const MAX_OUTPUT_LEN: usize = 80;

/// Why a sentence was not written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncodeError {
    /// The sentence is void: the engine does not say "no data" with a sentence.
    Void,
    /// The mode is not a live fix; the decoder would read the sentence as void.
    ModeNotLive,
    /// A number is not finite, or a distance is negative.
    InvalidNumber(&'static str),
    /// A position, angle or time that cannot be written.
    OutOfRange(&'static str),
    /// A waypoint name that is empty, too long or holds a character that may not be in one.
    InvalidName,
    /// The sentence would be longer than [`MAX_OUTPUT_LEN`].
    TooLong,
}

/// APB.
pub fn apb(talker: Talker, sentence: &Apb) -> Result<String, EncodeError> {
    let _ = (talker, sentence);
    Err(EncodeError::Void)
}

/// RMB.
pub fn rmb(talker: Talker, sentence: &Rmb) -> Result<String, EncodeError> {
    let _ = (talker, sentence);
    Err(EncodeError::Void)
}

/// XTE.
pub fn xte(talker: Talker, sentence: &Xte) -> Result<String, EncodeError> {
    let _ = (talker, sentence);
    Err(EncodeError::Void)
}

/// BWC.
pub fn bwc(talker: Talker, sentence: &Bwc) -> Result<String, EncodeError> {
    let _ = (talker, sentence);
    Err(EncodeError::Void)
}

/// BWR.
pub fn bwr(talker: Talker, sentence: &Bwr) -> Result<String, EncodeError> {
    let _ = (talker, sentence);
    Err(EncodeError::Void)
}

/// BOD.
pub fn bod(talker: Talker, sentence: &Bod) -> Result<String, EncodeError> {
    let _ = (talker, sentence);
    Err(EncodeError::Void)
}

/// WPL.
pub fn wpl(talker: Talker, sentence: &Wpl) -> Result<String, EncodeError> {
    let _ = (talker, sentence);
    Err(EncodeError::Void)
}

#[cfg(test)]
mod tests;
