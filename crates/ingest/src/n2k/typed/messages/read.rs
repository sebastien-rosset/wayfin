//! How a message reads a field of a decoded message. Anything unknown, reserved, out of range or
//! missing is `None` (SPEC-0128).

// Which readers are used depends on which definitions are chosen.
#![allow(dead_code)]

use crate::n2k::pgn::{DecodedField, Value};
use crate::n2k::typed::Decoded;

/// A code and, when the database has one, its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Named {
    /// The number as sent.
    pub code: u64,
    /// The database's name for it; `None` for a number it does not list.
    pub name: Option<&'static str>,
}

/// A value whose type another field of the message decides.
#[derive(Debug, Clone, PartialEq)]
pub enum AnyValue {
    /// A quantity, in SI units.
    Number(f64),
    /// A code.
    Code(u64),
    /// Bytes as they are.
    Bytes(Vec<u8>),
    /// Text.
    Text(String),
}

fn field<'a, 'p>(d: &'a Decoded<'p>, id: &str, repetition: usize) -> Option<&'a DecodedField<'p>> {
    d.fields
        .iter()
        .find(|f| f.info.id == id && f.repetition == repetition)
}

pub(super) fn quantity(d: &Decoded<'_>, id: &str, n: usize) -> Option<f64> {
    match field(d, id, n)?.value {
        Value::Number(v) => Some(v),
        Value::Code(c) => Some(c as f64),
        _ => None,
    }
}

pub(super) fn code(d: &Decoded<'_>, id: &str, n: usize) -> Option<u64> {
    match field(d, id, n)?.value {
        Value::Code(c) => Some(c),
        Value::Number(v) if v >= 0.0 => Some(v as u64),
        _ => None,
    }
}

pub(super) fn count(d: &Decoded<'_>, id: &str, n: usize) -> Option<u64> {
    code(d, id, n)
}

pub(super) fn signed(d: &Decoded<'_>, id: &str, n: usize) -> Option<i64> {
    match field(d, id, n)?.value {
        Value::Number(v) => Some(v as i64),
        Value::Code(c) => i64::try_from(c).ok(),
        _ => None,
    }
}

pub(super) fn flag(d: &Decoded<'_>, id: &str, n: usize) -> Option<bool> {
    match code(d, id, n)? {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

/// A lookup. A number the database does not list is kept without a name, except all ones, which is how
/// "not available" is sent.
pub(super) fn named(d: &Decoded<'_>, id: &str, n: usize) -> Option<Named> {
    let found = field(d, id, n)?;
    let Value::Code(code) = found.value else {
        return None;
    };
    let name = d.name(found);
    let all_ones = u64::MAX >> (64 - found.info.bit_length.clamp(1, 64));
    (name.is_some() || code != all_ones).then_some(Named { code, name })
}

pub(super) fn text(d: &Decoded<'_>, id: &str, n: usize) -> Option<String> {
    match &field(d, id, n)?.value {
        Value::Text(t) if !t.is_empty() => Some(t.clone()),
        _ => None,
    }
}

pub(super) fn bytes(d: &Decoded<'_>, id: &str, n: usize) -> Option<Vec<u8>> {
    let found = field(d, id, n)?;
    match &found.value {
        Value::Bytes(b) => Some(b.to_vec()),
        // Bytes that do not start at a byte are read as a number.
        Value::Code(c) => {
            let width = usize::from(found.info.bit_length).div_ceil(8);
            Some(c.to_le_bytes().get(..width)?.to_vec())
        }
        _ => None,
    }
}

pub(super) fn any(d: &Decoded<'_>, id: &str, n: usize) -> Option<AnyValue> {
    Some(match &field(d, id, n)?.value {
        Value::Number(v) => AnyValue::Number(*v),
        Value::Code(c) => AnyValue::Code(*c),
        Value::Bytes(b) => AnyValue::Bytes(b.to_vec()),
        Value::Text(t) => AnyValue::Text(t.clone()),
        _ => return None,
    })
}

/// How many repetitions of the set of these fields the message has.
/// One repetition of the repeating set on its own, where a field of the set inside it is at the
/// repetition that is its place in that set (SPEC-0177).
pub(super) fn table<'p>(d: &Decoded<'p>, n: usize) -> Decoded<'p> {
    let fields = d.fields.iter().filter(|f| f.repetition == n);
    Decoded {
        definition: d.definition,
        fields: fields
            .map(|f| DecodedField {
                repetition: f.inner,
                ..f.clone()
            })
            .collect(),
    }
}

pub(super) fn repetitions(d: &Decoded<'_>, ids: &[&str]) -> usize {
    d.fields
        .iter()
        .filter(|f| ids.contains(&f.info.id))
        .map(|f| f.repetition + 1)
        .max()
        .unwrap_or(0)
}

#[cfg(test)]
mod tests;

/// Whether a field was sent as "out of range" or "reserved", which [`Named`] leaves out.
pub(super) fn sentinel(d: &Decoded<'_>, id: &str) -> bool {
    d.fields.iter().any(|f| {
        f.info.id == id
            && matches!(
                f.value,
                crate::n2k::pgn::Value::OutOfRange | crate::n2k::pgn::Value::Reserved
            )
    })
}
