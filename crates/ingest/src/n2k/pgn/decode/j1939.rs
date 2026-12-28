//! What J1939 definitions mean beyond their layout (SPEC-0176).

use super::{Decoded, FieldInfo, FieldKind, Refusal, Value, read_bits};

/// The number of fault codes: the one definition whose SPN is split in two fields.
pub(crate) const FAULT_CODES: u32 = 65_226;

/// The bits of the SPN that its first field holds; the other three are above the failure mode.
pub(crate) const SPN_LOW_BITS: u32 = 16;

/// What a measurement's top byte says instead of a value: 0xFF not available, 0xFE an error, 0xFB
/// to 0xFD reserved.
///
/// A raw number whose value is inside the field's range is a value whatever its top byte (a gear
/// of 0xFB). The shorter fields' codes are in the table.
pub(super) fn no_value(info: &FieldInfo, raw: i128) -> Option<Value<'static>> {
    let measured = matches!(info.kind, FieldKind::Number | FieldKind::Duration);
    if !measured || info.signed || info.bit_length < 8 {
        return None;
    }
    let stated = raw as f64 * info.resolution + info.offset;
    let slack = info.resolution / 2.0;
    if info.range.is_some_and(|(_, high)| stated <= high + slack) {
        return None;
    }
    match raw >> (info.bit_length - 8) {
        0xFF => Some(Value::Unknown),
        0xFE => Some(Value::OutOfRange),
        0xFB..=0xFD => Some(Value::Reserved),
        _ => None,
    }
}

/// Applies the rules to a message that was read by its layout alone.
pub(super) fn apply(decoded: &mut Decoded<'_>, payload: &[u8]) {
    let definition = decoded.definition;
    let width: usize = definition.repeat.map_or(0, |repeat| {
        let start = usize::from(repeat.start_field).saturating_sub(1);
        definition
            .fields
            .iter()
            .skip(start)
            .take(usize::from(repeat.size))
            .map(|f| usize::from(f.bit_length))
            .sum()
    });
    // A field's bits in one repetition; a field outside the set has repetition 0.
    let raw = |info: &FieldInfo, repetition: usize| {
        let offset = usize::from(info.bit_offset) + repetition * width;
        read_bits(payload, offset, usize::from(info.bit_length), info.signed)
    };
    for field in &mut decoded.fields {
        if let Some(none) = raw(field.info, field.repetition).and_then(|r| no_value(field.info, r))
        {
            field.value = none;
        }
    }
    if definition.pgn != FAULT_CODES {
        return;
    }
    let find = |id: &str| definition.fields.iter().find(|f| f.id == id);
    let (Some(high), Some(method)) = (find("spnHigh"), find("cm")) else {
        return;
    };
    for field in &mut decoded.fields {
        if field.info.id != "spn" {
            continue;
        }
        let (Value::Code(low), Some(high), Some(method)) = (
            &field.value,
            raw(high, field.repetition),
            raw(method, field.repetition),
        ) else {
            continue;
        };
        // The older layout puts the bits elsewhere, so the number read would be another fault's.
        field.value = if method == 0 {
            let high = u64::try_from(high).unwrap_or(0);
            Value::Code(low | (high << SPN_LOW_BITS))
        } else {
            Value::Refused(Refusal::Reference)
        };
    }
    decoded.fields.retain(|f| f.info.id != "spnHigh");
}
