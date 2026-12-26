//! Writing the payload of a definition from field values (SPEC-0149), with the tables that
//! [`super::decode`] reads.

use super::{
    Definition, FieldInfo, FieldKind, MAX_REPEATS, Refusal, Transmission, Value, decode, lookup,
    to_si,
};
use crate::n2k::{MAX_PAYLOAD_LEN, rules};

/// What one frame holds, and what the ISO transport protocol holds.
const SINGLE_LEN: usize = 8;
const ISO_LEN: usize = 1785;

/// The widest field counted in ones that is read as a quantity, as in the reader.
const MAX_QUANTITY_BITS: u16 = 52;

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
    /// The same field and repetition has two values.
    Twice(String),
    /// A repetition before the last one has no value.
    Gap(usize),
    /// The reader would not take the value (SPEC-0140).
    Refused(&'static str, Refusal),
    /// Longer than the way the number is sent carries.
    TooLong,
    /// These values would be read as another definition of the number.
    OtherDefinition(&'static str),
    /// Another value than the one that tells this definition from the others.
    Match(&'static str),
    /// The field's layout is named by another field (keyed values, group functions).
    Unsupported(&'static str),
}

/// The payload of a message of this definition with these values.
pub fn encode(
    definition: &'static Definition,
    values: &[FieldValue<'_>],
) -> Result<Vec<u8>, EncodeError> {
    let fields = definition.fields;
    if let Some(keyed) = fields.iter().find(|f| is_keyed(f.kind)) {
        return Err(EncodeError::Unsupported(keyed.id));
    }
    let (start, size) = match definition.repeat {
        Some(repeat) => {
            let start = usize::from(repeat.start_field)
                .saturating_sub(1)
                .min(fields.len());
            (start, usize::from(repeat.size).min(fields.len() - start))
        }
        None => (fields.len(), 0),
    };
    let (plain, rest) = fields.split_at(start);
    let (set, after) = rest.split_at(size);

    let mut repetitions = 0;
    let mut seen = std::collections::BTreeSet::new();
    for value in values {
        if !seen.insert((value.id, value.repetition)) {
            return Err(EncodeError::Twice(value.id.to_owned()));
        }
        let written = |f: &FieldInfo| {
            f.id == value.id && !matches!(f.kind, FieldKind::Reserved | FieldKind::Spare)
        };
        if set.iter().any(written) && value.repetition < MAX_REPEATS {
            repetitions = repetitions.max(value.repetition + 1);
        } else if value.repetition != 0 || !plain.iter().chain(after).any(written) {
            return Err(EncodeError::NoSuchField(value.id.to_owned()));
        }
    }

    if let Some(gap) = (0..repetitions).find(|at| {
        !values
            .iter()
            .any(|v| v.repetition == *at && set.iter().any(|f| f.id == v.id))
    }) {
        return Err(EncodeError::Gap(gap));
    }

    let counter = definition
        .repeat
        .and_then(|r| r.count_field)
        .and_then(|order| usize::from(order).checked_sub(1));
    let mut writer = Writer {
        bytes: Vec::new(),
        cursor: 0,
        walked: definition.is_variable(),
        over: false,
    };
    let groups = core::iter::once((plain, 0))
        .chain((0..repetitions).map(|r| (set, r)))
        .chain(core::iter::once((after, 0)));
    let width: usize = set.iter().map(|f| usize::from(f.bit_length)).sum();
    for (group, repetition) in groups {
        let in_set = core::ptr::eq(group.as_ptr(), set.as_ptr()) && !set.is_empty();
        for (at, info) in group.iter().enumerate() {
            let given = values
                .iter()
                .find(|v| v.id == info.id && v.repetition == repetition)
                .map(|v| &v.value);
            let shift = if in_set { repetition * width } else { 0 };
            // The number of repetitions and the number of bytes follow from what they count.
            let count = if !in_set && counter.is_some_and(|c| fields.get(c) == Some(info)) {
                Some(repetitions as u64)
            } else {
                group
                    .get(at + 1)
                    .filter(|next| is_counted(next))
                    .map(|next| {
                        let bytes = values
                            .iter()
                            .find(|v| v.id == next.id && v.repetition == repetition)
                            .map_or(0, |v| match v.value {
                                Value::Bytes(bytes) => bytes.len(),
                                _ => 0,
                            });
                        ((bytes * 8) as f64 / next.resolution) as u64
                    })
            };
            writer.field(info, given, count, shift)?;
        }
    }
    let row = lookup(definition.pgn)
        .iter()
        .find(|row| row.id == definition.id);
    let fixed = row.and_then(|row| row.length).map_or(0, usize::from);
    writer.pad(writer.bytes.len().max(fixed) * 8);
    let carried = match row.map(|row| row.transmission) {
        Some(Transmission::Single) => SINGLE_LEN,
        Some(Transmission::Fast) => MAX_PAYLOAD_LEN,
        Some(Transmission::Iso) | None => ISO_LEN,
    };
    if writer.over || writer.bytes.len() > carried {
        return Err(EncodeError::TooLong);
    }
    judge(definition, &writer.bytes)?;
    Ok(writer.bytes)
}

/// What is written is read the same way as what arrives: by this definition, and with no value that
/// a rule refuses.
fn judge(definition: &'static Definition, payload: &[u8]) -> Result<(), EncodeError> {
    let Some(mut read) = decode(definition.pgn, payload) else {
        return Err(EncodeError::OtherDefinition(definition.id));
    };
    if read.definition.id != definition.id {
        return Err(EncodeError::OtherDefinition(read.definition.id));
    }
    rules::apply(&mut read);
    let refused = read.fields.iter().find_map(|f| match f.value {
        Value::Refused(why) => Some(EncodeError::Refused(f.info.id, why)),
        _ => None,
    });
    refused.map_or(Ok(()), Err)
}

fn is_keyed(kind: FieldKind) -> bool {
    matches!(
        kind,
        FieldKind::DynamicKey
            | FieldKind::DynamicLength
            | FieldKind::DynamicValue
            | FieldKind::FieldIndex
            | FieldKind::Variable
    )
}

/// Bytes whose number is in the field before.
fn is_counted(info: &FieldInfo) -> bool {
    info.kind == FieldKind::Binary && info.bit_length == 0
}

struct Writer {
    bytes: Vec<u8>,
    cursor: usize,
    /// The fields follow each other; the offsets of the table mean nothing.
    walked: bool,
    /// Something was written past what any message holds.
    over: bool,
}

impl Writer {
    /// Fills with ones up to a bit.
    fn pad(&mut self, to: usize) {
        while self.cursor < to {
            self.put(self.cursor, 1, 1);
            self.cursor += 1;
        }
        self.bytes
            .resize(self.bytes.len().max(to.div_ceil(8)), 0xFF);
    }

    fn put(&mut self, offset: usize, length: usize, raw: u64) {
        let end = offset + length;
        // Nothing grows past the longest message, whatever is asked for.
        if end > ISO_LEN * 8 {
            self.over = true;
            return;
        }
        if self.bytes.len() < end.div_ceil(8) {
            // Bits that nothing writes are ones.
            self.bytes.resize(end.div_ceil(8), 0xFF);
        }
        for bit in 0..length {
            let at = offset + bit;
            let mask = 1u8 << (at % 8);
            if let Some(byte) = self.bytes.get_mut(at / 8) {
                if (raw >> bit.min(63)) & 1 == 1 {
                    *byte |= mask;
                } else {
                    *byte &= !mask;
                }
            }
        }
    }

    fn put_bytes(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.put(self.cursor, 8, u64::from(*byte));
            self.cursor += 8;
        }
    }

    fn field(
        &mut self,
        info: &'static FieldInfo,
        given: Option<&Value<'_>>,
        count: Option<u64>,
        shift: usize,
    ) -> Result<(), EncodeError> {
        let range = || EncodeError::Range(info.id);
        let wrong = || EncodeError::WrongType(info.id);
        if self.walked && matches!(info.kind, FieldKind::StringLau | FieldKind::StringLz) {
            let text = match given {
                None | Some(Value::Unknown) => "",
                Some(Value::Text(text)) => text,
                Some(_) => return Err(wrong()),
            };
            let written = string(info.kind, text).ok_or_else(range)?;
            self.put_bytes(&written);
            return Ok(());
        }
        if is_counted(info) {
            match given {
                None | Some(Value::Unknown) => {}
                Some(Value::Bytes(bytes)) => self.put_bytes(bytes),
                Some(_) => return Err(wrong()),
            }
            return Ok(());
        }
        let length = usize::from(info.bit_length);
        let offset = if self.walked {
            self.cursor
        } else {
            usize::from(info.bit_offset) + shift
        };
        self.cursor = offset + length;
        let aligned = offset % 8 == 0 && length % 8 == 0;
        match info.kind {
            FieldKind::Reserved => self.put(offset, length, u64::MAX),
            FieldKind::Spare => self.put(offset, length, 0),
            FieldKind::Binary | FieldKind::IsoName | FieldKind::StringFix if aligned => {
                let mut bytes = match (given, info.kind) {
                    (None | Some(Value::Unknown), _) => Vec::new(),
                    (Some(Value::Text(text)), FieldKind::StringFix) => {
                        if !keeps(text) || text.len() > length / 8 {
                            return Err(range());
                        }
                        text.as_bytes().to_vec()
                    }
                    (Some(Value::Bytes(bytes)), FieldKind::Binary | FieldKind::IsoName) => {
                        if bytes.len() != length / 8 {
                            return Err(range());
                        }
                        bytes.to_vec()
                    }
                    _ => return Err(wrong()),
                };
                bytes.resize(length / 8, 0xFF);
                for (at, byte) in bytes.iter().enumerate() {
                    self.put(offset + at * 8, 8, u64::from(*byte));
                }
            }
            _ => {
                let raw = match (given, info.match_value, count) {
                    // The number that tells the definition apart, said as it is in the database.
                    (Some(Value::Code(code)), Some(matched), _) if *code == matched as u64 => {
                        matched as u64
                    }
                    (Some(value), Some(matched), _) => {
                        let same = raw_of(info, value).is_ok_and(|raw| raw == matched as u64);
                        if !same {
                            return Err(EncodeError::Match(info.id));
                        }
                        matched as u64
                    }
                    (None, Some(matched), _) => matched as u64,
                    (Some(value), None, count) => {
                        let raw = raw_of(info, value)?;
                        if count.is_some_and(|n| n != raw) {
                            return Err(range());
                        }
                        raw
                    }
                    (None, None, Some(count)) => raw_of(info, &counted(info, count))?,
                    (None, None, None) => info
                        .unknown
                        .map(|code| code as u64)
                        .ok_or(EncodeError::Missing(info.id))?,
                };
                self.put(offset, length, raw);
            }
        }
        Ok(())
    }
}

/// A count as the value its field holds.
fn counted(info: &FieldInfo, count: u64) -> Value<'static> {
    if is_quantity(info) {
        Value::Number(count as f64 * info.resolution + info.offset)
    } else {
        Value::Code(count)
    }
}

/// Whether the field is read as a quantity and not as a code.
fn is_quantity(info: &FieldInfo) -> bool {
    matches!(
        info.kind,
        FieldKind::Number | FieldKind::Duration | FieldKind::Time | FieldKind::Date
    ) && (info.bit_length <= MAX_QUANTITY_BITS || info.resolution != 1.0)
}

/// The raw number that reads back as this value.
fn raw_of(info: &FieldInfo, value: &Value<'_>) -> Result<u64, EncodeError> {
    let range = || EncodeError::Range(info.id);
    let code = |special: Option<i64>| special.map(|c| c as u64);
    let number = match value {
        Value::Unknown => return code(info.unknown).ok_or(EncodeError::Missing(info.id)),
        Value::OutOfRange => return code(info.out_of_range).ok_or_else(range),
        Value::Reserved => return code(info.reserved).ok_or_else(range),
        Value::Number(n) if is_quantity(info) || info.kind == FieldKind::Float => {
            let factor = to_si(info.unit).map_or(1.0, |(factor, _)| factor);
            let stated = n / factor;
            let slack = info.resolution.abs() / 2.0;
            let inside = info
                .range
                .is_none_or(|(low, high)| stated >= low - slack && stated <= high + slack);
            let steps = (stated - info.offset) / info.resolution;
            if !steps.is_finite() || !inside {
                return Err(range());
            }
            if info.kind == FieldKind::Float {
                let single = steps as f32;
                return match info.bit_length {
                    32 if single.is_finite() => Ok(u64::from(single.to_bits())),
                    64 => Ok(steps.to_bits()),
                    _ => Err(range()),
                };
            }
            // Past 2^64 the conversion saturates, and the width check refuses it.
            steps.round() as i128
        }
        Value::Code(code) if !is_quantity(info) && info.kind != FieldKind::Float => {
            let number = if info.signed {
                i128::from(*code as i64)
            } else {
                i128::from(*code)
            };
            let inside = info.range.is_none_or(|(low, high)| {
                let n = number as f64 * info.resolution + info.offset;
                n >= low && n <= high
            });
            if !inside {
                return Err(range());
            }
            number
        }
        _ => return Err(EncodeError::WrongType(info.id)),
    };
    let width = u32::from(info.bit_length.min(64));
    if width == 0 {
        return Err(range());
    }
    let (low, high) = if info.signed {
        (-(1i128 << (width - 1)), (1i128 << (width - 1)) - 1)
    } else {
        (0, (1i128 << width) - 1)
    };
    let special = [info.unknown, info.out_of_range, info.reserved]
        .iter()
        .any(|c| c.is_some_and(|c| i128::from(c) == number));
    if number < low || number > high || special {
        return Err(range());
    }
    Ok(number as u64 & (u64::MAX >> (64 - width)))
}

/// Whether the reader gives the text back: it trims what a sender pads with.
fn keeps(text: &str) -> bool {
    !text.ends_with(['\0', '\u{ff}', '@'])
}

/// A string whose length is in the payload, as `string_at` reads it; `None` when it cannot be kept.
fn string(kind: FieldKind, text: &str) -> Option<Vec<u8>> {
    if !keeps(text) {
        return None;
    }
    if kind == FieldKind::StringLz {
        let length = u8::try_from(text.len()).ok()?;
        let mut out = vec![length];
        out.extend(text.as_bytes());
        out.push(0);
        return Some(out);
    }
    let (control, body) = if text.is_ascii() {
        (1, text.as_bytes().to_vec())
    } else {
        if text.ends_with('\u{ffff}') {
            return None;
        }
        (0, text.encode_utf16().flat_map(u16::to_le_bytes).collect())
    };
    let length = u8::try_from(body.len().checked_add(2)?).ok()?;
    let mut out = vec![length, control];
    out.extend(body);
    Some(out)
}

#[cfg(test)]
mod tests;
