//! SPEC-0149 criteria 1 and 7: whatever a payload reads as, writing it either fails with a reason or
//! reads back the same. Shared by a test over random payloads and by the fuzz target `n2k_encode`.

use ingest::n2k::pgn::{FieldKind, FieldValue, Value, decode, definitions, encode, to_si};

/// Values that no payload gave: whatever they are, writing fails with a reason or reads back the same.
///
/// # Panics
///
/// When a payload that was written reads back differently.
pub fn check_values(pgn: u32, bytes: &[u8]) {
    let Some((pick, rest)) = bytes.split_first() else {
        return;
    };
    let all = definitions(pgn);
    let Some(definition) = all.get(usize::from(*pick) % all.len().max(1)) else {
        return;
    };
    let text = String::from_utf8_lossy(rest).into_owned();
    let values: Vec<FieldValue<'_>> = rest
        .as_chunks::<11>()
        .0
        .iter()
        .filter_map(|chunk| {
            let [field, repetition, kind, number @ ..] = *chunk;
            let info = definition
                .fields
                .get(usize::from(field) % definition.fields.len().max(1))?;
            let raw = u64::from_le_bytes(number);
            let value = match kind % 8 {
                0 => Value::Number(f64::from_bits(raw)),
                1 => Value::Number((raw % 100_000) as f64 * info.resolution),
                2 => Value::Code(raw),
                3 => Value::Code(raw % 8),
                4 => Value::Text(text.chars().take(usize::from(repetition)).collect()),
                5 => Value::Bytes(&rest[..usize::from(repetition).min(rest.len())]),
                6 => Value::OutOfRange,
                _ => Value::Unknown,
            };
            Some(FieldValue {
                id: info.id,
                repetition: usize::from(repetition % 4),
                value,
            })
        })
        .collect();
    if let Ok(written) = encode(definition, &values) {
        same(pgn, definition.id, &values, &written);
    }
}

/// # Panics
///
/// When a payload that was written reads back differently.
pub fn check(pgn: u32, payload: &[u8]) {
    let Some(first) = decode(pgn, payload) else {
        return;
    };
    let values: Vec<FieldValue<'_>> = first
        .fields
        .iter()
        // What is not there is left to the encoder.
        .filter(|f| f.value != Value::Unknown)
        .map(|f| FieldValue {
            id: f.info.id,
            repetition: f.repetition,
            value: f.value.clone(),
        })
        .collect();
    let Ok(written) = encode(first.definition, &values) else {
        return;
    };
    same(pgn, first.definition.id, &values, &written);
}

fn same(pgn: u32, id: &str, values: &[FieldValue<'_>], written: &[u8]) {
    let second = decode(pgn, written);
    let second = second.as_ref().filter(|d| d.definition.id == id);
    assert!(second.is_some(), "{pgn} {}", id);
    for wrote in values.iter().filter(|v| v.value != Value::Unknown) {
        let read = second.and_then(|d| {
            d.fields
                .iter()
                .find(|f| f.info.id == wrote.id && f.repetition == wrote.repetition)
        });
        let equal = read.is_some_and(|read| match (&wrote.value, &read.value) {
            (Value::Number(a), Value::Number(b)) => {
                let rounding = if read.info.kind == FieldKind::Float {
                    1e-6
                } else {
                    1e-12
                };
                let step = read.info.resolution.abs()
                    * to_si(read.info.unit).map_or(1.0, |(factor, _)| factor);
                (a - b).abs() <= step / 2.0 + a.abs() * rounding
            }
            // A match field is given as its number, whatever it is read as.
            (Value::Code(a), Value::Number(b)) if read.info.match_value.is_some() => {
                (*a as f64 * read.info.resolution + read.info.offset - b).abs()
                    < read.info.resolution / 2.0
            }
            (a, b) => a == b,
        });
        assert!(
            equal,
            "{pgn} {} {}: {:?} read as {:?} from {written:02X?}",
            id,
            wrote.id,
            wrote.value,
            read.map(|f| &f.value),
        );
    }
}
