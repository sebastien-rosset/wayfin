//! SPEC-0148 criteria 1 and 7: whatever a payload reads as, writing it either fails with a reason or
//! reads back the same. Shared by a test over random payloads and by the fuzz target `n2k_encode`.

use ingest::n2k::pgn::{FieldValue, Value, decode, encode};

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
    let second = decode(pgn, &written);
    let second = second
        .as_ref()
        .filter(|d| d.definition.id == first.definition.id);
    assert!(second.is_some(), "{pgn} {}", first.definition.id);
    for wrote in &values {
        let read = second.and_then(|d| {
            d.fields
                .iter()
                .find(|f| f.info.id == wrote.id && f.repetition == wrote.repetition)
        });
        let same = read.is_some_and(|read| match (&wrote.value, &read.value) {
            (Value::Number(a), Value::Number(b)) => (a - b).abs() <= a.abs() * 1e-6,
            (a, b) => a == b,
        });
        assert!(
            same,
            "{pgn} {} {}: {:?} read as {:?} from {written:02X?}",
            first.definition.id,
            wrote.id,
            wrote.value,
            read.map(|f| &f.value),
        );
    }
}
