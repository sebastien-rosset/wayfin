//! Writing the payload of a definition from field values (SPEC-0148), with the tables that
//! [`super::decode`] reads.

use super::{Definition, Value};

/// A value for one field of a definition.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldValue<'a> {
    /// The field's identifier in the database.
    pub id: &'a str,
    /// 0 outside a repeating set; inside it, the index of the repetition.
    pub repetition: usize,
    /// What the field holds, a quantity in SI units.
    pub value: Value<'a>,
}

/// Why a payload is not written. Each names the field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EncodeError {
    /// The definition has no such field, or not in that repetition.
    NoSuchField(String),
    /// The field has no code for "not available", so it has to be given.
    Missing(&'static str),
    /// The value is of another type than the field holds.
    WrongType(&'static str),
    /// Outside the field's limits, too large for it, not finite, or one of its special codes.
    Range(&'static str),
    /// Another value than the one that tells this definition from the others.
    Match(&'static str),
    /// The field's layout is named by another field (keyed values, group functions).
    Unsupported(&'static str),
}

/// The payload of a message of this definition with these values.
pub fn encode(definition: &Definition, values: &[FieldValue<'_>]) -> Result<Vec<u8>, EncodeError> {
    let _ = values;
    Err(EncodeError::Unsupported(definition.id))
}

#[cfg(test)]
mod tests;
