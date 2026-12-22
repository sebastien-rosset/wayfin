//! Reading the fields of a fixed-layout PGN (SPEC-0027). Stubs in the red phase.

use super::{Definition, FieldInfo};

/// The most repetitions of a repeating set that `decode` returns.
pub const MAX_REPEATS: usize = 255;

/// What one field holds.
#[derive(Debug, Clone, PartialEq)]
pub enum Value<'a> {
    Number(f64),
    Code(u64),
    Bytes(&'a [u8]),
    Text(String),
    Unknown,
    OutOfRange,
    Reserved,
}

/// One field of a decoded message.
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedField<'a> {
    pub info: &'static FieldInfo,
    pub repetition: usize,
    pub value: Value<'a>,
    pub unit: &'static str,
}

/// A decoded message.
#[derive(Debug, Clone, PartialEq)]
pub struct Decoded<'a> {
    pub definition: &'static Definition,
    pub fields: Vec<DecodedField<'a>>,
}

/// The bits of `payload` as an integer.
pub fn read_bits(
    _payload: &[u8],
    _bit_offset: usize,
    _bit_length: usize,
    _signed: bool,
) -> Option<i128> {
    None
}

/// The factor and the SI unit for a unit of the database.
pub fn to_si(_unit: &str) -> Option<(f64, &'static str)> {
    None
}

/// Decodes a payload with the definition of its number that matches.
pub fn decode(_pgn: u32, _payload: &[u8]) -> Option<Decoded<'_>> {
    None
}

#[cfg(test)]
mod tests;
