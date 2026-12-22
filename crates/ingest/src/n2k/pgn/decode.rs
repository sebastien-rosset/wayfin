//! Reading the fields of a fixed-layout PGN (SPEC-0027).
//!
//! The definitions are generated into `fields.rs`; this file reads a payload with them. Nothing here
//! panics: a field that does not fit in the payload is `Unknown`, and the number of repetitions of a
//! repeating set is bounded by the payload and by [`MAX_REPEATS`].

use super::{Definition, FieldInfo, FieldKind, definitions};

/// The most repetitions of a repeating set that [`decode`] returns (SPEC-0027 Decision 4).
pub const MAX_REPEATS: usize = 255;

/// The widest field counted in ones that is read as a quantity: an `f64` holds integers up to 2^53
/// exactly (Decision 2).
const MAX_QUANTITY_BITS: u16 = 52;

/// What one field holds.
#[derive(Debug, Clone, PartialEq)]
pub enum Value<'a> {
    /// A quantity: the raw number times the resolution plus the offset, in the field's unit
    /// (converted to SI when the unit is known to [`to_si`]).
    Number(f64),
    /// A number that names something and is not a quantity: a lookup, an MMSI, a PGN, an address, or
    /// a field too wide or too oddly placed to be a quantity.
    Code(u64),
    /// Bytes that are kept as they are.
    Bytes(&'a [u8]),
    /// Text, without its padding.
    Text(String),
    /// Not available: the raw value says so, or the payload ends before the field does.
    Unknown,
    /// The raw value says the real value is out of range.
    OutOfRange,
    /// The raw value is reserved.
    Reserved,
}

/// One field of a decoded message.
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedField<'a> {
    /// The field's definition.
    pub info: &'static FieldInfo,
    /// 0 outside a repeating set; inside it, the index of the repetition.
    pub repetition: usize,
    /// What the field holds.
    pub value: Value<'a>,
    /// The unit of a [`Value::Number`] after conversion; the database's unit otherwise.
    pub unit: &'static str,
}

/// A decoded message.
#[derive(Debug, Clone, PartialEq)]
pub struct Decoded<'a> {
    /// The definition that was used.
    pub definition: &'static Definition,
    /// The fields, in order; reserved and spare fields are not listed.
    pub fields: Vec<DecodedField<'a>>,
}

/// The bits of `payload` as an integer: bit 0 is the least significant bit of byte 0 and the value
/// is little-endian. `None` when the field has no bits, has more than 64, or ends past the payload.
pub fn read_bits(
    payload: &[u8],
    bit_offset: usize,
    bit_length: usize,
    signed: bool,
) -> Option<i128> {
    if bit_length == 0 || bit_length > 64 {
        return None;
    }
    let end = bit_offset.checked_add(bit_length)?;
    if end > payload.len().saturating_mul(8) {
        return None;
    }
    let first = bit_offset / 8;
    let last = (end - 1) / 8;
    // At most nine bytes (64 bits that start inside a byte): they fit in a u128.
    let mut gathered: u128 = 0;
    for (index, byte) in payload[first..=last].iter().enumerate() {
        gathered += u128::from(*byte) * (1u128 << (8 * index));
    }
    let mask = (1u128 << bit_length) - 1;
    let raw = (gathered >> (bit_offset % 8)) & mask;
    let value = i128::try_from(raw).ok()?;
    if signed && (raw >> (bit_length - 1)) & 1 == 1 {
        Some(value - (1i128 << bit_length))
    } else {
        Some(value)
    }
}

/// The factor that converts a unit of the database to SI, and the SI unit. `None` for a unit the
/// table does not know (SPEC-0027 criterion 9).
pub fn to_si(unit: &str) -> Option<(f64, &'static str)> {
    use core::f64::consts::PI;
    Some(match unit {
        "deg" => (PI / 180.0, "rad"),
        "semi-circle" => (PI, "rad"),
        "semi-circle/s" => (PI, "rad/s"),
        "%" => (0.01, "ratio"),
        "L" => (0.001, "m3"),
        "L/h" => (0.001 / 3600.0, "m3/s"),
        "km/h" => (1.0 / 3.6, "m/s"),
        "kWh" => (3_600_000.0, "J"),
        "Ah" => (3600.0, "C"),
        "rpm" => (PI / 30.0, "rad/s"),
        "m" => (1.0, "m"),
        "s" => (1.0, "s"),
        "rad" => (1.0, "rad"),
        "rad/s" => (1.0, "rad/s"),
        "V" => (1.0, "V"),
        "A" => (1.0, "A"),
        "K" => (1.0, "K"),
        "Pa" => (1.0, "Pa"),
        "m/s" => (1.0, "m/s"),
        "W" => (1.0, "W"),
        "Hz" => (1.0, "Hz"),
        "T" => (1.0, "T"),
        "dB" => (1.0, "dB"),
        "VA" => (1.0, "VA"),
        "VAR" => (1.0, "VAR"),
        "Cos Phi" => (1.0, "Cos Phi"),
        "ppm" => (1.0, "ppm"),
        "ppt" => (1.0, "ppt"),
        "m/m" => (1.0, "m/m"),
        "s/s" => (1.0, "s/s"),
        "sqrt(m)" => (1.0, "sqrt(m)"),
        "d" => (1.0, "d"),
        _ => return None,
    })
}

/// Decodes a payload with the first definition of the number whose match fields all equal the
/// payload's. `None` when the number has no fixed-layout definition or none of them matches.
pub fn decode(pgn: u32, payload: &[u8]) -> Option<Decoded<'_>> {
    let definition = definitions(pgn).iter().find(|d| matches(d, payload))?;
    Some(read(definition, payload))
}

/// Reads a payload with one definition.
pub(super) fn read<'a>(definition: &'static Definition, payload: &'a [u8]) -> Decoded<'a> {
    let mut fields = Vec::new();
    let (plain, set) = match definition.repeat {
        Some(repeat) => definition.fields.split_at(
            usize::from(repeat.start_field)
                .saturating_sub(1)
                .min(definition.fields.len()),
        ),
        None => (definition.fields, &definition.fields[..0]),
    };
    for info in plain {
        push(&mut fields, info, payload, 0, 0);
    }
    if let (Some(repeat), Some(first)) = (definition.repeat, set.first()) {
        let width: usize = set.iter().map(|f| usize::from(f.bit_length)).sum();
        let start = usize::from(first.bit_offset);
        let fit = payload
            .len()
            .saturating_mul(8)
            .saturating_sub(start)
            .checked_div(width)
            .unwrap_or(0);
        let count = repeat
            .count_field
            .and_then(|order| definition.fields.get(usize::from(order).checked_sub(1)?))
            .and_then(|info| match raw_value(info, payload, 0) {
                Raw::Number(n) => usize::try_from(n).ok(),
                _ => None,
            })
            .unwrap_or(fit);
        for repetition in 0..count.min(fit).min(MAX_REPEATS) {
            for info in set {
                push(&mut fields, info, payload, repetition * width, repetition);
            }
        }
    }
    Decoded { definition, fields }
}

fn matches(definition: &Definition, payload: &[u8]) -> bool {
    definition.fields.iter().all(|info| match info.match_value {
        None => true,
        Some(wanted) => {
            read_bits(
                payload,
                usize::from(info.bit_offset),
                usize::from(info.bit_length),
                info.signed,
            ) == Some(i128::from(wanted))
        }
    })
}

fn push<'a>(
    out: &mut Vec<DecodedField<'a>>,
    info: &'static FieldInfo,
    payload: &'a [u8],
    shift: usize,
    repetition: usize,
) {
    if matches!(info.kind, FieldKind::Reserved | FieldKind::Spare) {
        return;
    }
    let (value, unit) = value_of(info, payload, shift);
    out.push(DecodedField {
        info,
        repetition,
        value,
        unit,
    });
}

/// A field's raw integer, or why there is none.
enum Raw {
    Number(i128),
    Missing,
    Special(Special),
}

#[derive(Clone, Copy)]
enum Special {
    Unknown,
    OutOfRange,
    Reserved,
}

fn raw_value(info: &FieldInfo, payload: &[u8], shift: usize) -> Raw {
    let offset = usize::from(info.bit_offset).saturating_add(shift);
    let Some(raw) = read_bits(payload, offset, usize::from(info.bit_length), info.signed) else {
        return Raw::Missing;
    };
    let is = |special: Option<i64>| special.is_some_and(|s| i128::from(s) == raw);
    if is(info.unknown) {
        Raw::Special(Special::Unknown)
    } else if is(info.out_of_range) {
        Raw::Special(Special::OutOfRange)
    } else if is(info.reserved) {
        Raw::Special(Special::Reserved)
    } else {
        Raw::Number(raw)
    }
}

fn value_of<'a>(
    info: &'static FieldInfo,
    payload: &'a [u8],
    shift: usize,
) -> (Value<'a>, &'static str) {
    let offset = usize::from(info.bit_offset).saturating_add(shift);
    let length = usize::from(info.bit_length);
    let aligned = offset % 8 == 0 && length % 8 == 0;
    match info.kind {
        FieldKind::Binary | FieldKind::IsoName | FieldKind::StringFix if aligned => {
            let bytes = payload.get(offset / 8..(offset + length) / 8);
            let value = match (bytes, info.kind) {
                (None, _) => Value::Unknown,
                (Some(bytes), FieldKind::StringFix) => Value::Text(text(bytes)),
                (Some(bytes), _) => Value::Bytes(bytes),
            };
            (value, info.unit)
        }
        FieldKind::Float => in_si(float(info, payload, offset), info.unit),
        _ => {
            let value = match raw_value(info, payload, shift) {
                Raw::Missing => Value::Unknown,
                Raw::Special(Special::Unknown) => Value::Unknown,
                Raw::Special(Special::OutOfRange) => Value::OutOfRange,
                Raw::Special(Special::Reserved) => Value::Reserved,
                Raw::Number(raw) => number_or_code(info, raw),
            };
            in_si(value, info.unit)
        }
    }
}

fn number_or_code<'a>(info: &FieldInfo, raw: i128) -> Value<'a> {
    let quantity = matches!(
        info.kind,
        FieldKind::Number | FieldKind::Duration | FieldKind::Time | FieldKind::Date
    );
    // A wide field with a resolution is a measurement (129029 counts latitude in 1e-16 degrees on 64
    // bits, and `f64` keeps 1e-15); a wide field counted in ones is a counter whose every bit matters.
    if quantity && (info.bit_length <= MAX_QUANTITY_BITS || info.resolution != 1.0) {
        Value::Number(raw as f64 * info.resolution + info.offset)
    } else {
        // Wrapping is the point: a 64-bit signed field keeps its two's complement bits.
        Value::Code(raw as u64)
    }
}

fn float<'a>(info: &FieldInfo, payload: &[u8], offset: usize) -> Value<'a> {
    let Some(raw) = read_bits(payload, offset, usize::from(info.bit_length), false) else {
        return Value::Unknown;
    };
    let number = match info.bit_length {
        32 => f64::from(f32::from_bits(raw as u32)),
        64 => f64::from_bits(raw as u64),
        _ => return Value::Unknown,
    };
    let scaled = number * info.resolution + info.offset;
    if scaled.is_finite() {
        Value::Number(scaled)
    } else {
        Value::OutOfRange
    }
}

/// Strips the padding a sender adds at the end of a string.
fn text(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .rposition(|b| !matches!(b, 0x00 | 0xFF | b'@'))
        .map_or(0, |i| i + 1);
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

/// Converts a quantity to SI when its unit is known; anything else keeps the database's unit.
fn in_si<'a>(value: Value<'a>, unit: &'static str) -> (Value<'a>, &'static str) {
    match (value, unit) {
        (Value::Number(n), unit) => match to_si(unit) {
            Some((factor, si)) => (Value::Number(n * factor), si),
            None => (Value::Number(n), unit),
        },
        other => other,
    }
}

#[cfg(test)]
mod tests;
