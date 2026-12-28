//! SPEC-0177: a repeating set inside another, as the database table dumps of PGN 130822 have it.

#![allow(clippy::expect_used, clippy::panic)]

use ingest::n2k::pgn::{
    Decoded, EncodeError, FieldValue, MAX_REPEATS, Value, decode, definitions, encode,
};
use ingest::n2k::typed::messages::{self, Message};

/// A dump of `section`: what comes before the first table, then `tables`.
fn dump(section: u8, tables: &[u8]) -> Vec<u8> {
    let mut payload = vec![
        // Who sends it, a marker, the command with its reserved bits and the address.
        0x13, 0x99, 0xff, 0xc6, 0, section, // The item, its value, `sub` and the token.
        1, 0, 0, 0, 0, 0, 0x34, 0x12,
    ];
    payload.extend_from_slice(tables);
    payload
}

/// A table that says it has `count` records, followed by the records given.
fn table(count: u16, values: &[f32]) -> Vec<u8> {
    let mut bytes = count.to_le_bytes().to_vec();
    for value in values {
        bytes.push(4);
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}

fn read(payload: &[u8]) -> Decoded<'_> {
    decode(130_822, payload).expect("a definition")
}

/// (table, record, value) of every record value.
fn records(decoded: &Decoded<'_>) -> Vec<(usize, usize, f64)> {
    decoded
        .fields
        .iter()
        .filter(|f| f.info.id == "value")
        .map(|f| match f.value {
            Value::Number(n) => (f.repetition, f.inner, n),
            ref other => panic!("{other:?}"),
        })
        .collect()
}

/// (table, count) of every table.
fn counts(decoded: &Decoded<'_>) -> Vec<(usize, f64)> {
    decoded
        .fields
        .iter()
        .filter(|f| f.info.id == "count")
        .map(|f| match f.value {
            Value::Number(n) => (f.repetition, n),
            ref other => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn every_table_and_record_is_read_in_order() {
    // Criterion 2, for each of the six definitions.
    for section in [11, 12, 13, 14, 15, 18] {
        let payload = dump(
            section,
            &[table(2, &[1.5, -0.25]), table(0, &[]), table(1, &[8.0])].concat(),
        );
        let decoded = read(&payload);
        assert_eq!(
            decoded.definition.id,
            format!("navicoUdbDatabaseTableDump{section}")
        );
        assert_eq!(counts(&decoded), [(0, 2.0), (1, 0.0), (2, 1.0)]);
        assert_eq!(records(&decoded), [(0, 0, 1.5), (0, 1, -0.25), (2, 0, 8.0)]);
        assert!(
            decoded
                .fields
                .iter()
                .filter(|f| !matches!(f.info.id, "length" | "value"))
                .all(|f| f.inner == 0)
        );
    }
}

#[test]
fn a_cut_record_is_dropped_and_ends_the_walk() {
    // Criterion 3.
    let mut payload = dump(11, &table(7, &[1.0, 2.0]));
    payload.pop();
    let decoded = read(&payload);
    assert_eq!(counts(&decoded), [(0, 7.0)]);
    assert_eq!(records(&decoded), [(0, 0, 1.0)]);
}

#[test]
fn a_count_that_is_cut_or_not_available_is_not_returned() {
    // Criterion 3.
    for tail in [&[7_u8][..], &[0xff, 0xff, 4, 0, 0, 0, 0], &[0xfe, 0xff]] {
        let payload = dump(12, &[table(1, &[3.0]), tail.to_vec()].concat());
        let decoded = read(&payload);
        assert_eq!(counts(&decoded), [(0, 1.0)], "{tail:?}");
        assert_eq!(records(&decoded), [(0, 0, 3.0)], "{tail:?}");
    }
}

#[test]
fn tables_and_records_are_limited() {
    // Criterion 4.
    let empty = dump(13, &table(0, &[]).repeat(MAX_REPEATS + 5));
    assert_eq!(counts(&read(&empty)).len(), MAX_REPEATS);

    let long = vec![1.0_f32; MAX_REPEATS + 3];
    let count = u16::try_from(long.len()).expect("a count");
    let payload = dump(13, &[table(count, &long), table(1, &[2.0])].concat());
    let decoded = read(&payload);
    assert_eq!(counts(&decoded), [(0, f64::from(count))]);
    assert_eq!(records(&decoded).len(), MAX_REPEATS);
}

#[test]
fn each_message_holds_its_tables() {
    // Criterion 5.
    let payload = dump(15, &[table(2, &[1.5, -0.25]), table(0, &[])].concat());
    let Some(Message::NavicoUdbDatabaseTableDump15(message)) = messages::decode(130_822, &payload)
    else {
        panic!("not the message");
    };
    assert_eq!(message.token, Some(0x1234));
    assert_eq!(message.items.len(), 2);
    assert_eq!(message.items[0].count, Some(2));
    let values: Vec<_> = message.items[0].records.iter().map(|r| r.value).collect();
    assert_eq!(values, [Some(1.5), Some(-0.25)]);
    assert_eq!(message.items[0].records[1].length, Some(4));
    assert_eq!(message.items[1].count, Some(0));
    assert!(message.items[1].records.is_empty());
}

fn given<'a>(
    id: &'a str,
    repetition: usize,
    inner: usize,
    value: Value<'static>,
) -> FieldValue<'a> {
    FieldValue {
        id,
        repetition,
        inner,
        value,
    }
}

fn written(extra: &[FieldValue<'_>]) -> Result<Vec<u8>, EncodeError> {
    let definition = definitions(130_822)
        .iter()
        .find(|d| d.id == "navicoUdbDatabaseTableDump11")
        .expect("the definition");
    let fixed = [
        ("manufacturerCode", Value::Code(275)),
        ("industryCode", Value::Code(4)),
        ("command", Value::Number(6.0)),
        ("address", Value::Number(0.0)),
        ("section", Value::Number(11.0)),
        ("item", Value::Number(1.0)),
        ("objectValue", Value::Number(0.0)),
        ("sub", Value::Bytes(&[0, 0, 0])),
        ("token", Value::Number(f64::from(0x1234))),
    ];
    let mut values: Vec<_> = fixed
        .into_iter()
        .map(|(id, value)| given(id, 0, 0, value))
        .collect();
    values.extend_from_slice(extra);
    encode(definition, &values)
}

fn record(table: usize, inner: usize, value: f64) -> [FieldValue<'static>; 2] {
    [
        given("length", table, inner, Value::Number(4.0)),
        given("value", table, inner, Value::Number(value)),
    ]
}

#[test]
fn tables_are_written_as_they_are_read() {
    // Criterion 6: the counts are filled in.
    let values = [
        record(0, 0, 1.5).to_vec(),
        record(0, 1, -0.25).to_vec(),
        vec![given("count", 1, 0, Value::Number(0.0))],
        record(2, 0, 8.0).to_vec(),
    ]
    .concat();
    let payload = written(&values).expect("a payload");
    assert_eq!(
        payload,
        dump(
            11,
            &[table(2, &[1.5, -0.25]), table(0, &[]), table(1, &[8.0])].concat()
        )
    );
}

#[test]
fn a_wrong_count_or_a_gap_is_refused() {
    // Criterion 6.
    let mut values = record(0, 0, 1.0).to_vec();
    values.push(given("count", 0, 0, Value::Number(2.0)));
    assert_eq!(written(&values), Err(EncodeError::Range("count")));

    let gap = [record(0, 0, 1.0), record(0, 2, 1.0)].concat();
    assert_eq!(written(&gap), Err(EncodeError::Gap(1)));
    let gap = [record(0, 0, 1.0), record(2, 0, 1.0)].concat();
    assert_eq!(written(&gap), Err(EncodeError::Gap(1)));
    assert_eq!(
        written(&[given("token", 0, 1, Value::Number(1.0))]),
        Err(EncodeError::NoSuchField("token".to_owned()))
    );
}

#[test]
fn an_index_outside_a_set_is_refused() {
    // Criterion 6.
    assert_eq!(
        written(&[given("count", 0, 1, Value::Number(1.0))]),
        Err(EncodeError::NoSuchField("count".to_owned()))
    );
}

#[test]
fn every_recorded_table_dump_is_read_as_its_bytes_say() {
    // Criterion 7. The recording is in canboat's plain form: time, priority, number, source,
    // destination, length, bytes.
    let recording =
        include_str!("../../../third-party-data/nmea2000/open-ships-n2k/testdata/h5000-tables.raw");
    let mut seen = 0;
    for line in recording.lines() {
        let parts: Vec<_> = line.split(',').collect();
        if parts.get(2) != Some(&"130822") {
            continue;
        }
        let payload: Vec<u8> = parts[6..]
            .iter()
            .filter_map(|p| u8::from_str_radix(p.trim(), 16).ok())
            .collect();
        let decoded = read(&payload);
        if !decoded
            .definition
            .id
            .starts_with("navicoUdbDatabaseTableDump1")
        {
            continue;
        }
        seen += 1;
        let mut wanted = Vec::new();
        let (mut at, mut table) = (14, 0);
        'tables: while at + 2 <= payload.len() {
            let count = usize::from(u16::from_le_bytes([payload[at], payload[at + 1]]));
            at += 2;
            for n in 0..count {
                let Some(&[_, a, b, c, d]) = payload.get(at..at + 5) else {
                    break 'tables;
                };
                wanted.push((table, n, f64::from(f32::from_le_bytes([a, b, c, d]))));
                at += 5;
            }
            table += 1;
        }
        assert!(!wanted.is_empty());
        assert_eq!(records(&decoded), wanted);
    }
    assert!(seen >= 6, "{seen}");
}
