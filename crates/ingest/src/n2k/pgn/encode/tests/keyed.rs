//! Keyed values (SPEC-0149 criteria 9 to 11).

use super::{given, named, same, sample};
use crate::n2k::pgn::encode::{EncodeError, FieldValue, encode};
use crate::n2k::pgn::{
    Decoded, Definition, FieldInfo, FieldKind, Names, Value, all_definitions, decode,
};

/// The table of the definition's key, when it has one.
fn table(definition: &'static Definition) -> &'static [(u64, FieldInfo)] {
    definition
        .fields
        .iter()
        .find_map(|f| match f.names {
            Names::Keys(table) => Some(table),
            _ => None,
        })
        .unwrap_or(&[])
}

pub(super) fn first_key(definition: &'static Definition) -> Option<(u64, &'static FieldInfo)> {
    table(definition).first().map(|(key, entry)| (*key, entry))
}

fn all<'a, 'p>(decoded: &'a Decoded<'p>, id: &str) -> Vec<&'a Value<'p>> {
    decoded
        .fields
        .iter()
        .filter(|f| f.info.id == id)
        .map(|f| &f.value)
        .collect()
}

/// The values that tell a definition from the others, and a key with its value.
fn record(
    definition: &'static Definition,
    key: u64,
    value: Value<'static>,
) -> Vec<FieldValue<'static>> {
    let id = |kind| {
        definition
            .fields
            .iter()
            .find(|f| f.kind == kind)
            .expect("field")
            .id
    };
    let mut values: Vec<FieldValue<'static>> = definition
        .fields
        .iter()
        .filter(|f| f.match_value.is_none() && f.unknown.is_none())
        .filter(|f| !matches!(f.kind, FieldKind::Reserved | FieldKind::Spare))
        .filter(|f| {
            !matches!(
                f.kind,
                FieldKind::DynamicKey | FieldKind::DynamicLength | FieldKind::DynamicValue
            )
        })
        .filter_map(|f| sample(f).map(|v| given(f.id, v)))
        .collect();
    values.push(given(id(FieldKind::DynamicKey), Value::Code(key)));
    values.push(given(id(FieldKind::DynamicValue), value));
    values
}

#[test]
fn every_key_of_every_table_writes_what_it_reads() {
    let mut keys = 0;
    for definition in all_definitions() {
        // A rename names a key and carries no value of it.
        if !definition
            .fields
            .iter()
            .any(|f| f.kind == FieldKind::DynamicValue)
        {
            continue;
        }
        for (key, entry) in table(definition) {
            let Some(value) = sample(entry) else {
                continue;
            };
            let values = record(definition, *key, value.clone());
            let payload = encode(definition, &values)
                .unwrap_or_else(|e| unreachable!("{} {key}: {e:?}", definition.id));
            let decoded = decode(definition.pgn, &payload).expect("decodes");
            assert_eq!(decoded.definition.id, definition.id);
            let read = decoded
                .fields
                .iter()
                .find(|f| f.info.id == "value")
                .unwrap_or_else(|| {
                    unreachable!(
                        "{} {key}: {payload:02X?} {:?}",
                        definition.id, decoded.fields
                    )
                });
            assert_eq!(read.info.name, entry.name, "{} {key}", definition.id);
            assert!(
                same(&value, &read.value, read.info),
                "{} {key}: {value:?} read {:?}",
                definition.id,
                read.value
            );
            keys += 1;
        }
    }
    assert!(keys > 400, "{keys}");
}

#[test]
fn a_record_length_is_written_from_its_value() {
    let bg = named("bGKeyValueData", 130_824);
    let (key, entry) = first_key(bg).expect("key");
    let value = sample(entry).expect("sample");
    let mut values = record(bg, key, value.clone());
    let mut second = record(bg, key, value);
    second.retain(|v| matches!(v.id, "key" | "value"));
    for v in &mut second {
        v.repetition = 1;
    }
    values.extend(second);
    let payload = encode(bg, &values).expect("written");
    let width = usize::from(entry.bit_length / 8);
    assert_eq!(payload.len(), 2 + 2 * (2 + width));
    let decoded = decode(130_824, &payload).expect("decodes");
    assert_eq!(all(&decoded, "length"), [&Value::Code(width as u64); 2]);

    values.push(given("length", Value::Code(width as u64 + 1)));
    assert_eq!(encode(bg, &values), Err(EncodeError::Range("length")));
}

#[test]
fn a_key_that_no_table_has_takes_bytes() {
    let bg = named("bGKeyValueData", 130_824);
    let payload = encode(bg, &record(bg, 4000, Value::Bytes(&[1, 2, 3]))).expect("written");
    let decoded = decode(130_824, &payload).expect("decodes");
    assert_eq!(all(&decoded, "value"), [&Value::Bytes(&[1, 2, 3])]);
    assert_eq!(
        encode(bg, &record(bg, 4000, Value::Number(1.0))),
        Err(EncodeError::WrongType("value"))
    );
    // A record counts its value in four bits.
    assert_eq!(
        encode(bg, &record(bg, 4000, Value::Bytes(&[0; 16]))),
        Err(EncodeError::Range("length"))
    );
}

#[test]
fn a_value_is_held_to_what_its_key_says() {
    let bg = named("bGKeyValueData", 130_824);
    let (key, _) = first_key(bg).expect("key");
    assert_eq!(
        encode(bg, &record(bg, key, Value::Text("x".into()))),
        Err(EncodeError::WrongType("value"))
    );
    assert_eq!(
        encode(bg, &record(bg, key, Value::Number(1e12))),
        Err(EncodeError::Range("value"))
    );
    // A value that is not given is "not available" at the width of its key.
    let mut values = record(bg, key, Value::Unknown);
    values.retain(|v| v.id != "value");
    let payload = encode(bg, &values).expect("written");
    let decoded = decode(130_824, &payload).expect("decodes");
    assert_eq!(all(&decoded, "value"), [&Value::Unknown]);
}

#[test]
fn a_value_needs_its_key() {
    let bg = named("bGKeyValueData", 130_824);
    assert_eq!(
        encode(bg, &[given("value", Value::Bytes(&[1]))]),
        Err(EncodeError::Missing("key"))
    );
}

/// Found by the fuzz target `n2k_encode`.
#[test]
fn a_value_of_no_bytes_is_not_written() {
    let bg = named("bGKeyValueData", 130_824);
    assert_eq!(
        encode(bg, &record(bg, 4000, Value::Bytes(&[]))),
        Err(EncodeError::Range("value"))
    );
}

#[test]
fn a_key_has_its_codes_for_no_reading() {
    let bg = named("bGKeyValueData", 130_824);
    let (key, _) = first_key(bg).expect("key");
    for value in [Value::OutOfRange, Value::Reserved] {
        let payload = encode(bg, &record(bg, key, value.clone())).expect("written");
        let decoded = decode(130_824, &payload).expect("decodes");
        assert_eq!(all(&decoded, "value"), [&value]);
    }
}

/// The Navico object dump names data types that no table describes.
#[test]
fn a_definition_without_a_table_takes_bytes_or_none() {
    let dump = named("navicoUdbDatabaseObjectDump", 130_822);
    let with = |value: Option<Value<'static>>| {
        let mut values = vec![given("class", Value::Number(1.0))];
        values.extend(value.map(|v| given("value", v)));
        encode(dump, &values)
    };
    for value in [Some(Value::Bytes(&[7, 8])), None] {
        let payload = with(value.clone()).expect("written");
        let decoded = decode(130_822, &payload).expect("decodes");
        assert_eq!(decoded.definition.id, dump.id);
        assert_eq!(
            all(&decoded, "value"),
            [&value.unwrap_or(Value::Unknown)],
            "{payload:02X?}"
        );
    }
}
