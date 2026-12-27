//! SPEC-0128: what each reader makes of each kind of value, over fields built by hand.

use super::*;
use crate::n2k::pgn::{Definition, FieldInfo, FieldKind, Names};

const fn info(id: &'static str, bit_length: u16, names: Names) -> FieldInfo {
    FieldInfo {
        id,
        name: id,
        kind: FieldKind::Number,
        bit_offset: 0,
        bit_length,
        signed: false,
        resolution: 1.0,
        offset: 0.0,
        unit: "",
        match_value: None,
        unknown: None,
        out_of_range: None,
        reserved: None,
        range: None,
        names,
    }
}

static PLAIN: FieldInfo = info("plain", 24, Names::Unnamed);
static SHORT: FieldInfo = info("short", 3, Names::Values(&[(1, "one")]));
static SET: FieldInfo = info("set", 8, Names::Unnamed);
static DEFINITION: Definition = Definition {
    pgn: 0,
    id: "test",
    fields: &[],
    repeat: None,
};

fn decoded(fields: Vec<DecodedField<'_>>) -> Decoded<'_> {
    Decoded {
        definition: &DEFINITION,
        fields,
    }
}

fn one<'a>(info: &'static FieldInfo, value: Value<'a>) -> Decoded<'a> {
    decoded(vec![DecodedField {
        info,
        repetition: 0,
        inner: 0,
        value,
        unit: "",
    }])
}

fn number(value: f64) -> Decoded<'static> {
    one(&PLAIN, Value::Number(value))
}

fn coded(value: u64) -> Decoded<'static> {
    one(&PLAIN, Value::Code(value))
}

#[test]
fn a_quantity_is_a_number_or_a_code() {
    assert_eq!(quantity(&number(-2.5), "plain", 0), Some(-2.5));
    assert_eq!(quantity(&coded(7), "plain", 0), Some(7.0));
    assert_eq!(quantity(&one(&PLAIN, Value::Unknown), "plain", 0), None);
    assert_eq!(quantity(&number(1.0), "other", 0), None);
    assert_eq!(quantity(&number(1.0), "plain", 1), None);
}

#[test]
fn a_code_is_never_read_from_a_negative_number() {
    assert_eq!(code(&coded(7), "plain", 0), Some(7));
    assert_eq!(code(&number(7.0), "plain", 0), Some(7));
    assert_eq!(code(&number(0.0), "plain", 0), Some(0));
    assert_eq!(code(&number(-1.0), "plain", 0), None);
    assert_eq!(count(&coded(3), "plain", 0), Some(3));
}

#[test]
fn a_signed_number_is_a_number_or_a_code_that_fits() {
    assert_eq!(signed(&number(-3.0), "plain", 0), Some(-3));
    assert_eq!(signed(&coded(3), "plain", 0), Some(3));
    assert_eq!(signed(&coded(u64::MAX), "plain", 0), None);
}

#[test]
fn a_flag_is_zero_or_one() {
    assert_eq!(flag(&coded(0), "plain", 0), Some(false));
    assert_eq!(flag(&coded(1), "plain", 0), Some(true));
    assert_eq!(flag(&coded(2), "plain", 0), None);
}

/// Three bits: seven is all ones, "not available".
#[test]
fn a_lookup_keeps_a_number_without_a_name_unless_it_is_all_ones() {
    let read = |value| named(&one(&SHORT, Value::Code(value)), "short", 0);
    assert_eq!(
        read(1),
        Some(Named {
            code: 1,
            name: Some("one")
        })
    );
    assert_eq!(
        read(6),
        Some(Named {
            code: 6,
            name: None
        })
    );
    assert_eq!(read(7), None);
}

#[test]
fn a_text_that_is_empty_is_no_text() {
    let read = |value: &str| text(&one(&PLAIN, Value::Text(value.to_owned())), "plain", 0);
    assert_eq!(read("Alki"), Some("Alki".to_owned()));
    assert_eq!(read(""), None);
    assert_eq!(text(&number(1.0), "plain", 0), None);
}

#[test]
fn bytes_are_kept_or_taken_from_a_code_of_the_fields_width() {
    let kept = one(&PLAIN, Value::Bytes(&[1, 2]));
    assert_eq!(bytes(&kept, "plain", 0), Some(vec![1, 2]));
    assert_eq!(bytes(&coded(0x03_02_01), "plain", 0), Some(vec![1, 2, 3]));
    assert_eq!(bytes(&number(1.0), "plain", 0), None);
}

#[test]
fn any_value_keeps_its_kind() {
    let read = |value| any(&one(&PLAIN, value), "plain", 0);
    assert_eq!(read(Value::Number(1.5)), Some(AnyValue::Number(1.5)));
    assert_eq!(read(Value::Code(4)), Some(AnyValue::Code(4)));
    assert_eq!(read(Value::Bytes(&[9])), Some(AnyValue::Bytes(vec![9])));
    let text = "x".to_owned();
    assert_eq!(read(Value::Text(text.clone())), Some(AnyValue::Text(text)));
    assert_eq!(read(Value::Unknown), None);
}

#[test]
fn the_repetitions_are_counted_to_the_last_one_that_is_there() {
    let at = |repetition| DecodedField {
        info: &SET,
        repetition,
        inner: 0,
        value: Value::Code(1),
        unit: "",
    };
    assert_eq!(repetitions(&decoded(vec![at(0), at(2)]), &["set"]), 3);
    assert_eq!(repetitions(&decoded(vec![at(1)]), &["set"]), 2);
    assert_eq!(repetitions(&decoded(vec![at(1)]), &["other"]), 0);
}
