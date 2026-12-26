use super::{EncodeError, FieldValue, encode};
use crate::n2k::pgn::{
    Definition, FieldInfo, FieldKind, Refusal, Value, all_definitions, decode, definitions, lookup,
    to_si,
};

fn named(definition: &str, pgn: u32) -> &'static Definition {
    definitions(pgn)
        .iter()
        .find(|d| d.id == definition)
        .expect("definition")
}

fn given<'a>(id: &'a str, value: Value<'static>) -> FieldValue<'a> {
    FieldValue {
        id,
        repetition: 0,
        value,
    }
}

fn read<'a>(definition: &'static Definition, payload: &'a [u8], id: &str) -> Value<'a> {
    let decoded = decode(definition.pgn, payload).expect("decodes");
    assert_eq!(decoded.definition.id, definition.id);
    decoded
        .fields
        .iter()
        .find(|f| f.info.id == id)
        .expect("field")
        .value
        .clone()
}

fn close(a: f64, b: f64, step: f64) {
    assert!((a - b).abs() <= step / 2.0 + a.abs() * 1e-12, "{a} != {b}");
}

/// The size in SI of one step of a field.
fn step_of(info: &FieldInfo) -> f64 {
    info.resolution.abs() * to_si(info.unit).map_or(1.0, |(factor, _)| factor)
}

#[test]
fn a_cross_track_error_is_written_in_eight_bytes_and_reads_back() {
    let xte = named("crossTrackError", 129_283);
    let payload = encode(
        xte,
        &[
            given("sid", Value::Number(7.0)),
            given("xteMode", Value::Code(0)),
            given("navigationTerminated", Value::Code(0)),
            given("xte", Value::Number(-12.34)),
        ],
    )
    .expect("written");
    assert_eq!(payload.len(), 8);
    assert_eq!(&payload[6..], [0xFF, 0xFF], "reserved bits are ones");
    match read(xte, &payload, "xte") {
        Value::Number(n) => close(n, -12.34, 0.01),
        other => panic_free(&other),
    }
}

/// `panic!` is denied also in tests.
fn panic_free(value: &Value<'_>) {
    assert!(matches!(value, Value::Number(_)), "{value:?}");
}

#[test]
fn a_field_that_is_not_given_is_not_available() {
    let navigation = named("navigationData", 129_284);
    let payload = encode(navigation, &[]).expect("written");
    for id in ["distanceToWaypoint", "destinationLatitude", "etaDate"] {
        assert_eq!(read(navigation, &payload, id), Value::Unknown, "{id}");
    }
    assert_eq!(payload.len(), 34);
}

#[test]
fn the_fields_that_tell_a_definition_apart_are_written() {
    let proprietary = all_definitions()
        .iter()
        .find(|d| d.id == "simnetKeepAlive")
        .expect("definition");
    // "reply" has no "not available" code, so it has to be given.
    assert_eq!(encode(proprietary, &[]), Err(EncodeError::Missing("reply")));
    let payload = encode(proprietary, &[given("reply", Value::Number(0.0))]);
    assert_eq!(payload.as_ref().err(), None);
    let decoded = payload.as_ref().ok().and_then(|p| decode(61_184, p));
    assert_eq!(decoded.map(|d| d.definition.id), Some("simnetKeepAlive"));
}

#[test]
fn a_match_field_cannot_be_contradicted() {
    let proprietary = named("simnetKeepAlive", 61_184);
    let result = encode(proprietary, &[given("manufacturerCode", Value::Code(1))]);
    assert_eq!(result, Err(EncodeError::Match("manufacturerCode")));
}

#[test]
fn values_that_cannot_be_written_are_refused() {
    let xte = named("crossTrackError", 129_283);
    for (value, wanted) in [
        (Value::Number(f64::NAN), EncodeError::Range("xte")),
        (Value::Number(f64::INFINITY), EncodeError::Range("xte")),
        (Value::Number(1e12), EncodeError::Range("xte")),
        // The raw numbers of "not available" and "out of range".
        (Value::Number(21_474_836.47), EncodeError::Range("xte")),
        (Value::Number(21_474_836.46), EncodeError::Range("xte")),
        (Value::Text("left".into()), EncodeError::WrongType("xte")),
    ] {
        assert_eq!(encode(xte, &[given("xte", value)]), Err(wanted));
    }
    assert_eq!(
        encode(xte, &[given("xteMode", Value::Code(16))]),
        Err(EncodeError::Range("xteMode"))
    );
    assert_eq!(
        encode(xte, &[given("nothing", Value::Code(1))]),
        Err(EncodeError::NoSuchField("nothing".into()))
    );
    let mut again = given("xte", Value::Number(1.0));
    again.repetition = 1;
    assert_eq!(
        encode(xte, &[again]),
        Err(EncodeError::NoSuchField("xte".into()))
    );
}

#[test]
fn a_repeating_set_is_written_with_its_count_and_names() {
    let route = named("navigationRouteWpInformation", 129_285);
    let waypoint = |repetition, id, value| FieldValue {
        id,
        repetition,
        value,
    };
    let payload = encode(
        route,
        &[
            given("routeName", Value::Text("Way home".into())),
            waypoint(0, "wpId", Value::Number(1.0)),
            waypoint(0, "wpName", Value::Text("Pier".into())),
            waypoint(1, "wpId", Value::Number(2.0)),
            waypoint(1, "wpName", Value::Text("Ånga".into())),
        ],
    )
    .expect("written");
    let decoded = decode(129_285, &payload).expect("decodes");
    let names: Vec<_> = decoded
        .fields
        .iter()
        .filter(|f| f.info.id == "wpName")
        .map(|f| f.value.clone())
        .collect();
    assert_eq!(
        names,
        [Value::Text("Pier".into()), Value::Text("Ånga".into())]
    );
    assert_eq!(read(route, &payload, "nitems"), Value::Number(2.0));
    assert_eq!(
        read(route, &payload, "routeName"),
        Value::Text("Way home".into())
    );
}

/// A value inside the limits of a field, and what it must read back as.
fn sample(info: &'static FieldInfo) -> Option<Value<'static>> {
    let width = usize::from(info.bit_length);
    match info.kind {
        FieldKind::Reserved | FieldKind::Spare => None,
        FieldKind::StringFix if width.is_multiple_of(8) => {
            Some(Value::Text("abcdefgh".chars().take(width / 8).collect()))
        }
        FieldKind::StringLau | FieldKind::StringLz => Some(Value::Text("abc".into())),
        FieldKind::Binary | FieldKind::IsoName
            if width.is_multiple_of(8) && info.bit_offset.is_multiple_of(8) && width > 0 =>
        {
            Some(Value::Bytes(&[0x5A; 512][..width / 8]))
        }
        FieldKind::Binary if width == 0 => Some(Value::Bytes(&[0x5A, 0x5B])),
        FieldKind::Float => Some(Value::Number(1.5 * step_of(info))),
        FieldKind::Number | FieldKind::Duration | FieldKind::Time | FieldKind::Date
            if width <= 52 || info.resolution != 1.0 =>
        {
            let factor = to_si(info.unit).map_or(1.0, |(factor, _)| factor);
            let low = info.range.map_or(0.0, |r| r.0).max(info.offset);
            // Not 1, which tells some definitions apart from others.
            let high = info.range.map_or(f64::INFINITY, |r| r.1);
            Some(Value::Number(
                (low + 2.0 * info.resolution).min(high) * factor,
            ))
        }
        _ => {
            let low = info.range.map_or(0.0, |r| r.0).max(1.0);
            Some(Value::Code(low as u64))
        }
    }
}

fn same(wrote: &Value<'_>, read: &Value<'_>, info: &FieldInfo) -> bool {
    match (wrote, read) {
        (Value::Number(a), Value::Number(b)) => {
            // A float field holds four bytes.
            let rounding = if info.kind == FieldKind::Float {
                1e-6
            } else {
                1e-12
            };
            (a - b).abs() <= step_of(info) / 2.0 + a.abs() * rounding
        }
        // A match field is given as its number, whatever it is read as.
        (Value::Code(a), Value::Number(b)) if info.match_value.is_some() => {
            (*a as f64 * info.resolution + info.offset - b).abs() < info.resolution / 2.0
        }
        _ => wrote == read,
    }
}

#[test]
fn every_definition_writes_what_it_reads() {
    let mut unsupported = 0;
    for definition in all_definitions() {
        let keyed = definition.fields.iter().any(|f| {
            matches!(
                f.kind,
                FieldKind::DynamicKey
                    | FieldKind::DynamicLength
                    | FieldKind::DynamicValue
                    | FieldKind::Variable
                    | FieldKind::FieldIndex
            )
        });
        if keyed {
            unsupported += 1;
            assert!(matches!(
                encode(definition, &[]),
                Err(EncodeError::Unsupported(_))
            ));
            continue;
        }
        let values: Vec<FieldValue<'_>> = definition
            .fields
            .iter()
            .filter_map(|info| {
                let value = match info.match_value {
                    Some(wanted) => Value::Code(u64::try_from(wanted).ok()?),
                    None => sample(info)?,
                };
                // A count is left to the encoder.
                let counts = definition.repeat.is_some_and(|r| {
                    r.count_field
                        .and_then(|n| definition.fields.get(usize::from(n) - 1))
                        .is_some_and(|c| c.id == info.id)
                });
                let counts_bytes = definition.fields.windows(2).any(|w| {
                    w[0].id == info.id && w[1].kind == FieldKind::Binary && w[1].bit_length == 0
                });
                (!counts && !counts_bytes).then_some(given(info.id, value))
            })
            .collect();
        let payload = match encode(definition, &values) {
            Ok(payload) => payload,
            // Its fixed texts are longer than a fast packet carries.
            Err(EncodeError::TooLong)
                if definition
                    .fields
                    .iter()
                    .map(|f| usize::from(f.bit_length))
                    .sum::<usize>()
                    > 223 * 8 =>
            {
                continue;
            }
            Err(error) => {
                assert_eq!(None, Some(error), "{} {}", definition.pgn, definition.id);
                continue;
            }
        };
        if let Some(length) = lookup(definition.pgn)
            .iter()
            .find(|row| row.id == definition.id)
            .and_then(|row| row.length)
        {
            assert!(
                payload.len() >= usize::from(length),
                "{} {}: {} < {length}",
                definition.pgn,
                definition.id,
                payload.len()
            );
        }
        let decoded = decode(definition.pgn, &payload).expect("decodes");
        assert_eq!(decoded.definition.id, definition.id, "{}", definition.pgn);
        for wrote in &values {
            let found = decoded.fields.iter().find(|f| f.info.id == wrote.id);
            let found = found.expect("field read back");
            assert!(
                same(&wrote.value, &found.value, found.info),
                "{} {} {}: wrote {:?}, read {:?}",
                definition.pgn,
                definition.id,
                wrote.id,
                wrote.value,
                found.value
            );
        }
    }
    assert!(unsupported < 30, "{unsupported}");
}

#[test]
fn a_field_given_twice_is_refused() {
    let xte = named("crossTrackError", 129_283);
    let result = encode(
        xte,
        &[
            given("xte", Value::Number(5.0)),
            given("xte", Value::Number(-900.0)),
        ],
    );
    assert_eq!(result, Err(EncodeError::Twice("xte".into())));
}

#[test]
fn what_the_reader_refuses_is_not_written() {
    for (pgn, definition, id, value) in [
        (
            127_237,
            "headingTrackControl",
            "headingToSteerCourse",
            core::f64::consts::TAU + 0.001,
        ),
        (
            127_245,
            "rudder",
            "angleOrder",
            core::f64::consts::PI + 0.001,
        ),
        (129_284, "navigationData", "etaTime", 86_401.0),
    ] {
        let result = encode(named(definition, pgn), &[given(id, Value::Number(value))]);
        assert!(result.is_err(), "{id}: {result:?}");
    }
    // A bearing means nothing when what it is measured from is in error.
    let result = encode(
        named("navigationData", 129_284),
        &[
            given("courseBearingReference", Value::Code(2)),
            given("bearingPositionToDestinationWaypoint", Value::Number(1.0)),
        ],
    );
    assert_eq!(
        result,
        Err(EncodeError::Refused(
            "bearingPositionToDestinationWaypoint",
            Refusal::Reference
        ))
    );
}

#[test]
fn a_repeating_set_has_no_gaps() {
    let route = named("navigationRouteWpInformation", 129_285);
    let result = encode(
        route,
        &[FieldValue {
            id: "wpId",
            repetition: 3,
            value: Value::Number(1.0),
        }],
    );
    assert_eq!(result, Err(EncodeError::Gap(0)));
}

#[test]
fn a_payload_that_no_transport_carries_is_refused() {
    let route = named("navigationRouteWpInformation", 129_285);
    let values: Vec<_> = (0..100)
        .map(|repetition| FieldValue {
            id: "wpId",
            repetition,
            value: Value::Number(1.0),
        })
        .collect();
    assert_eq!(encode(route, &values), Err(EncodeError::TooLong));
}

#[test]
fn texts_and_bytes_that_do_not_fit_are_refused_and_spare_bits_are_zero() {
    let product = named("productInformation", 126_996);
    let long = "x".repeat(33);
    assert_eq!(
        encode(product, &[given("modelId", Value::Text(long))]),
        Err(EncodeError::Range("modelId"))
    );
    let claim = named("isoAddressClaim", 60_928);
    assert!(claim.fields.iter().any(|f| f.kind == FieldKind::Spare));
    // The fields with no "not available" code have to be given.
    let required: Vec<_> = claim
        .fields
        .iter()
        .filter(|f| f.unknown.is_none() && f.match_value.is_none())
        .filter_map(|f| sample(f).map(|value| given(f.id, value)))
        .collect();
    let payload = encode(claim, &required);
    let spare = claim
        .fields
        .iter()
        .find(|f| f.kind == FieldKind::Spare)
        .expect("spare");
    assert_eq!(payload.as_ref().err(), None);
    let bits = payload.ok().and_then(|p| {
        crate::n2k::pgn::read_bits(
            &p,
            usize::from(spare.bit_offset),
            usize::from(spare.bit_length),
            false,
        )
    });
    assert_eq!(bits, Some(0));
}

#[test]
fn bytes_past_the_longest_message_are_refused() {
    let data = vec![0_u8; 4096];
    let binary = named("aisBinaryBroadcastMessage", 129_797);
    // Every field with no "not available" code, and then far too many bytes.
    let mut values: Vec<FieldValue<'_>> = binary
        .fields
        .iter()
        .filter(|f| f.unknown.is_none() && f.match_value.is_none() && f.bit_length > 0)
        .filter_map(|f| sample(f).map(|value| given(f.id, value)))
        .collect();
    values.push(FieldValue {
        id: "binaryData",
        repetition: 0,
        value: Value::Bytes(&data),
    });
    assert_eq!(encode(binary, &values), Err(EncodeError::TooLong));
}

#[test]
fn one_repetition_is_enough_and_there_are_at_most_255() {
    let route = named("navigationRouteWpInformation", 129_285);
    let at = |repetition| FieldValue {
        id: "wpId",
        repetition,
        value: Value::Number(1.0),
    };
    let payload = encode(route, &[at(0)]).expect("one waypoint");
    assert_eq!(read(route, &payload, "nitems"), Value::Number(1.0));
    assert_eq!(
        encode(route, &[at(255)]),
        Err(EncodeError::NoSuchField("wpId".into()))
    );
}
