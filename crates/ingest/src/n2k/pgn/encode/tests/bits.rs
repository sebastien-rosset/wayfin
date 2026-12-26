//! Binary data counted in bits (SPEC-0149 criterion 15).

use super::{given, named, sample};
use crate::n2k::pgn::encode::{EncodeError, FieldValue, encode};
use crate::n2k::pgn::{Value, decode};

fn broadcast(bits: f64, data: &'static [u8]) -> Vec<FieldValue<'static>> {
    let binary = named("aisBinaryBroadcastMessage", 129_797);
    let mut values: Vec<_> = binary
        .fields
        .iter()
        .filter(|f| f.unknown.is_none() && f.match_value.is_none() && f.bit_length > 0)
        .filter(|f| f.id != "numberOfBitsInBinaryDataField")
        .filter_map(|f| sample(f).map(|value| given(f.id, value)))
        .collect();
    values.push(given("numberOfBitsInBinaryDataField", Value::Number(bits)));
    values.push(given("binaryData", Value::Bytes(data)));
    values
}

#[test]
fn a_count_of_bits_that_is_not_whole_bytes_is_written() {
    let binary = named("aisBinaryBroadcastMessage", 129_797);
    let payload = encode(binary, &broadcast(21.0, &[1, 2, 0x15])).expect("written");
    let decoded = decode(129_797, &payload).expect("decodes");
    let value = |id| {
        decoded
            .fields
            .iter()
            .find(|f| f.info.id == id)
            .map(|f| f.value.clone())
    };
    assert_eq!(
        value("numberOfBitsInBinaryDataField"),
        Some(Value::Number(21.0))
    );
    assert_eq!(value("binaryData"), Some(Value::Bytes(&[1, 2, 0x15])));
}

#[test]
fn a_count_of_bits_has_to_fit_the_bytes() {
    let binary = named("aisBinaryBroadcastMessage", 129_797);
    for bits in [16.0, 25.0] {
        assert_eq!(
            encode(binary, &broadcast(bits, &[1, 2, 3])),
            Err(EncodeError::Range("numberOfBitsInBinaryDataField")),
            "{bits}"
        );
    }
}
