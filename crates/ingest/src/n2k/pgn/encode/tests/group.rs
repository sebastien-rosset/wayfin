//! Group functions (SPEC-0149 criteria 12 to 14).

use super::{named, same, sample};
use crate::n2k::pgn::encode::{EncodeError, FieldValue, encode};
use crate::n2k::pgn::{
    Definition, FieldKind, Refusal, Value, all_definitions, decode, definitions,
};

fn at<'a>(id: &'a str, repetition: usize, value: Value<'static>) -> FieldValue<'a> {
    FieldValue {
        id,
        repetition,
        inner: 0,
        value,
    }
}

fn given<'a>(id: &'a str, value: Value<'static>) -> FieldValue<'a> {
    at(id, 0, value)
}

fn command() -> &'static Definition {
    named("nmeaCommandGroupFunction", 126_208)
}

#[test]
fn a_command_writes_the_fields_it_names() {
    // Heading/track control: field 6 is a lookup, field 9 an angle.
    let target = definitions(127_237).first().expect("target");
    let angle = &target.fields[10];
    let value = sample(angle).expect("sample");
    let values = [
        given("functionCode", Value::Code(1)),
        given("pgn", Value::Code(127_237)),
        at("parameter", 0, Value::Code(11)),
        at("value", 0, value.clone()),
    ];
    let payload = encode(command(), &values).expect("written");
    let decoded = decode(126_208, &payload).expect("decodes");
    assert_eq!(decoded.definition.id, "nmeaCommandGroupFunction");
    let read = decoded
        .fields
        .iter()
        .find(|f| f.info.id == angle.id)
        .expect("named field");
    assert!(same(&value, &read.value, read.info), "{:?}", read.value);
    let count = decoded
        .fields
        .iter()
        .find(|f| f.info.id == "numberOfParameters")
        .expect("count");
    assert_eq!(count.value, Value::Number(1.0));
}

/// Every field of every definition that a group function can name.
#[test]
fn every_named_field_writes_what_it_reads() {
    let mut written = 0;
    for target in all_definitions() {
        let proprietary =
            matches!(target.pgn, 61_184 | 65_280..=65_535 | 126_720 | 130_816..=131_071);
        let matched = |id| {
            target
                .fields
                .iter()
                .find(|f| f.id == id)
                .and_then(|f| u64::try_from(f.match_value?).ok())
        };
        let header: Vec<_> = if proprietary {
            let Some(manufacturer) = matched("manufacturerCode") else {
                continue;
            };
            let industry = matched("industryCode").unwrap_or(4);
            vec![
                given("manufacturerCode", Value::Code(manufacturer)),
                given("industryCode", Value::Code(industry)),
            ]
        } else {
            Vec::new()
        };
        for (index, info) in target.fields.iter().enumerate() {
            let matched = info.match_value.and_then(|m| u64::try_from(m).ok());
            let Some(value) = matched.map(Value::Code).or_else(|| sample(info)) else {
                continue;
            };
            let definition = named("nmeaWriteFieldsGroupFunction", 126_208);
            let mut values = vec![
                given("functionCode", Value::Code(5)),
                given("pgn", Value::Code(u64::from(target.pgn))),
                given("uniqueId", Value::Number(1.0)),
                at("parameter", 0, Value::Code(index as u64 + 1)),
                at("value", 0, value.clone()),
            ];
            values.extend(header.clone());
            let payload = match encode(definition, &values) {
                Ok(payload) => payload,
                // Keyed and nested values, or several definitions for one manufacturer.
                Err(EncodeError::Unsupported(_)) => continue,
                // The sample misses a limit of the field itself.
                Err(EncodeError::Range(_)) if super::super::raw_of(info, &value).is_err() => {
                    continue;
                }
                Err(EncodeError::Refused(..)) => continue,
                // A field longer than a fast packet carries.
                Err(EncodeError::TooLong) if info.bit_length > 200 * 8 => continue,
                Err(e) => unreachable!("{} {}: {e:?}", target.pgn, info.id),
            };
            let decoded = decode(126_208, &payload).expect("decodes");
            let read = decoded.fields.last().expect("value");
            assert_eq!(read.info.id, info.id, "{}", target.pgn);
            assert!(
                same(&value, &read.value, read.info),
                "{} {}: {value:?} read {:?}",
                target.pgn,
                info.id,
                read.value
            );
            written += 1;
        }
    }
    assert!(written > 2000, "{written}");
}

#[test]
fn selections_and_parameters_are_counted() {
    let definition = named("nmeaReadFieldsReplyGroupFunction", 126_208);
    let target = definitions(127_501).first().expect("target");
    let first = sample(&target.fields[0]).expect("sample");
    let values = [
        given("functionCode", Value::Code(4)),
        given("pgn", Value::Code(127_501)),
        given("uniqueId", Value::Number(1.0)),
        at("selectionParameter", 0, Value::Code(1)),
        at("selectionValue", 0, first.clone()),
        at("parameter", 0, Value::Code(1)),
        at("value", 0, first.clone()),
        at("parameter", 1, Value::Code(1)),
        at("value", 1, first),
    ];
    let payload = encode(definition, &values).expect("written");
    let decoded = decode(126_208, &payload).expect("decodes");
    let count = |id| {
        decoded
            .fields
            .iter()
            .find(|f| f.info.id == id)
            .map(|f| f.value.clone())
    };
    assert_eq!(count("numberOfSelectionPairs"), Some(Value::Number(1.0)));
    assert_eq!(count("numberOfParameters"), Some(Value::Number(2.0)));
}

#[test]
fn a_value_whose_width_is_not_known_is_not_written() {
    let base = |pgn, number| {
        [
            given("functionCode", Value::Code(1)),
            given("pgn", Value::Code(pgn)),
            at("parameter", 0, Value::Code(number)),
            at("value", 0, Value::Code(1)),
        ]
    };
    // No such number, and no such field.
    for values in [base(1, 1), base(127_237, 200), base(127_237, 0)] {
        assert_eq!(
            encode(command(), &values),
            Err(EncodeError::Unsupported("value"))
        );
    }
}

#[test]
fn group_values_that_cannot_be_are_refused() {
    let header = [
        given("functionCode", Value::Code(1)),
        given("pgn", Value::Code(127_237)),
    ];
    let with = |more: &[FieldValue<'static>]| {
        let mut values = header.to_vec();
        values.extend_from_slice(more);
        encode(command(), &values)
    };
    assert_eq!(
        with(&[at("value", 0, Value::Code(1))]),
        Err(EncodeError::Missing("parameter"))
    );
    assert_eq!(
        with(&[at("parameter", 1, Value::Code(1))]),
        Err(EncodeError::Gap(0))
    );
    assert_eq!(
        with(&[given("manufacturerCode", Value::Code(1))]),
        Err(EncodeError::NoSuchField("manufacturerCode".into()))
    );
    assert_eq!(
        with(&[given("numberOfParameters", Value::Number(1.0))]),
        Err(EncodeError::Range("numberOfParameters"))
    );
    assert_eq!(
        with(&[at("selectionValue", 0, Value::Code(1))]),
        Err(EncodeError::NoSuchField("selectionValue".into()))
    );
}

#[test]
fn a_request_without_parameters_is_written() {
    let request = named("nmeaRequestGroupFunction", 126_208);
    let payload = encode(
        request,
        &[
            given("functionCode", Value::Code(0)),
            given("pgn", Value::Code(127_245)),
        ],
    )
    .expect("written");
    let decoded = decode(126_208, &payload).expect("decodes");
    assert!(
        decoded
            .fields
            .iter()
            .all(|f| f.info.kind != FieldKind::Variable)
    );
    assert_eq!(decoded.definition.id, "nmeaRequestGroupFunction");
}

#[test]
fn a_named_value_is_held_to_the_rules_of_its_own_number() {
    let target = definitions(127_237).first().expect("target");
    let index = target
        .fields
        .iter()
        .position(|f| f.id == "rudderLimit")
        .expect("field") as u64
        + 1;
    let limit = |radians| {
        encode(
            command(),
            &[
                given("functionCode", Value::Code(1)),
                given("pgn", Value::Code(127_237)),
                at("parameter", 0, Value::Code(index)),
                at("value", 0, Value::Number(radians)),
            ],
        )
    };
    assert!(limit(0.5).is_ok());
    // Inside the database's range for the field, past what SPEC-0140 takes.
    assert_eq!(
        limit(4.0),
        Err(EncodeError::Refused("rudderLimit", Refusal::Range))
    );
}

#[test]
fn a_pair_without_its_value_is_written_as_a_field_not_given() {
    let header = [
        given("functionCode", Value::Code(1)),
        given("pgn", Value::Code(127_237)),
    ];
    let mut values = header.to_vec();
    values.push(at("parameter", 0, Value::Code(11)));
    let payload = encode(command(), &values).expect("written");
    let decoded = decode(126_208, &payload).expect("decodes");
    assert_eq!(
        decoded.fields.last().map(|f| &f.value),
        Some(&Value::Unknown)
    );
    // A number that is "not available" is no number.
    let mut values = header.to_vec();
    values.push(at("parameter", 0, Value::Unknown));
    assert_eq!(
        encode(command(), &values),
        Err(EncodeError::Missing("parameter"))
    );
}

#[test]
fn a_keyed_value_cannot_be_named() {
    let values = [
        given("functionCode", Value::Code(1)),
        given("pgn", Value::Code(130_845)),
        given("manufacturerCode", Value::Code(1857)),
        at("parameter", 0, Value::Code(1)),
        at("value", 0, Value::Code(1857)),
        at("parameter", 1, Value::Code(10)),
        at("value", 1, Value::Code(1)),
    ];
    // "manufacturerCode" is no header field of a command: it is given as a parameter.
    let mut values = values.to_vec();
    values.retain(|v| v.id != "manufacturerCode");
    assert_eq!(
        encode(command(), &values),
        Err(EncodeError::Unsupported("value"))
    );
}
