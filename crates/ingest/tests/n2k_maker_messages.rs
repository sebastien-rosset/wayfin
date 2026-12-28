//! SPEC-0178: manufacturer messages that the recordings hold and canboat does not define. The payloads
//! are made by hand from the layouts of the spec.

#![allow(clippy::expect_used, clippy::panic)]

use std::f64::consts::PI;

use ingest::n2k::pgn::{Decoded, Value, decode};
use ingest::n2k::typed::typed;

fn read<'a>(pgn: u32, payload: &'a [u8], id: &str) -> Decoded<'a> {
    let decoded = decode(pgn, payload).unwrap_or_else(|| panic!("{pgn} is not defined"));
    assert_eq!(decoded.definition.id, id);
    decoded
}

fn value<'a>(decoded: &Decoded<'a>, id: &str) -> Value<'a> {
    decoded
        .fields
        .iter()
        .find(|f| f.info.id == id)
        .unwrap_or_else(|| panic!("{} has no {id}", decoded.definition.id))
        .value
        .clone()
}

fn near(decoded: &Decoded<'_>, id: &str, wanted: f64) {
    match value(decoded, id) {
        Value::Number(got) => assert!((got - wanted).abs() < 1e-9, "{id}: {got} is not {wanted}"),
        other => panic!("{id}: {other:?}"),
    }
}

#[test]
fn raymarine_magnetic_variation_is_read_in_radians() {
    // Criterion 1.
    let east = [0x3b, 0x9f, 0xff, 0xe8, 0x03, 0xff, 0xff, 0xff];
    near(
        &read(65311, &east, "seatalkMagneticVariation"),
        "variation",
        0.1,
    );
    let west = [0x3b, 0x9f, 0xff, 0x18, 0xfc, 0xff, 0xff, 0xff];
    near(
        &read(65311, &west, "seatalkMagneticVariation"),
        "variation",
        -0.1,
    );
    let none = [0x3b, 0x9f, 0xff, 0xff, 0x7f, 0xff, 0xff, 0xff];
    let decoded = read(65311, &none, "seatalkMagneticVariation");
    assert_eq!(value(&decoded, "variation"), Value::Unknown);
}

#[test]
fn raymarine_keep_alive_and_simrad_mode_change_are_named() {
    // Criteria 2 and 3.
    read(65384, &[0x3b, 0x9f, 0, 0, 0, 0, 0, 0], "seatalkKeepAlive");
    let change = [0x41, 0x9f, 0x00, 0x1d, 0x80, 0, 0, 0];
    let decoded = read(65305, &change, "simnetPilotModeChange");
    assert_eq!(value(&decoded, "model"), Value::Code(0));
    assert_eq!(value(&decoded, "value"), Value::Number(128.0));
}

#[test]
fn seatalk_heading_and_rudder_are_read() {
    // Criterion 4. 9C U1 VW RR with U = 0xD (quadrant 1, both extra bits set), VW = 10, RR = -2.
    let payload = [0x3b, 0x9f, 0xf0, 0x81, 0x9c, 0xd1, 0x0a, 0xfe];
    let decoded = read(126720, &payload, "seatalk1HeadingAndRudder");
    near(&decoded, "headingQuadrant", PI / 2.0);
    near(&decoded, "headingTwoDegrees", 20.0_f64.to_radians());
    near(&decoded, "headingOneDegree", 1.0_f64.to_radians());
    near(&decoded, "turningRightAndOneDegree", 1.0_f64.to_radians());
    near(&decoded, "rudderPosition", (-2.0_f64).to_radians());
}

#[test]
fn simrad_change_course_reply_of_command_type_2_is_read() {
    // Criterion 5: 1 degree to starboard, sent by the pilot at address 7.
    let payload = [
        0x41, 0x9f, 0x07, 0xff, 0xff, 0x02, 0x1a, 0x00, 0x03, 0xae, 0x00, 0xff,
    ];
    let decoded = read(130851, &payload, "simnetApCommandReplyChangeCourseType2");
    assert_eq!(value(&decoded, "address"), Value::Code(7));
    assert_eq!(value(&decoded, "direction"), Value::Code(3));
    near(&decoded, "angle", 0.0174);
}

#[test]
fn each_has_a_typed_message_when_it_carries_a_value() {
    // Criterion 6. The keep-alive carries nothing, so it has none.
    for (pgn, payload) in [
        (65311, &[0x3b, 0x9f, 0xff, 0xe8, 0x03, 0xff, 0xff, 0xff][..]),
        (65305, &[0x41, 0x9f, 0x00, 0x1d, 0x80, 0, 0, 0]),
        (126720, &[0x3b, 0x9f, 0xf0, 0x81, 0x9c, 0xd1, 0x0a, 0xfe]),
        (
            130851,
            &[
                0x41, 0x9f, 0x07, 0xff, 0xff, 0x02, 0x1a, 0x00, 0x03, 0xae, 0x00, 0xff,
            ],
        ),
    ] {
        assert!(typed(pgn, payload).is_some(), "{pgn}");
    }
}
