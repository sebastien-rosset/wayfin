//! SPEC-0176: the J1939 messages an engine gateway puts on the NMEA 2000 bus.

#![allow(clippy::expect_used, clippy::panic)]

use std::f64::consts::PI;
use std::time::Duration;

use ingest::n2k::fast::Limits;
use ingest::n2k::pgn::{
    Decoded, EncodeError, FieldValue, Refusal, Value, all_definitions, decode, encode, is_fast,
};
use ingest::n2k::stream::{GatewayFormat, GatewayReader};
use ingest::n2k::typed::{Typed, typed};

const RPM: f64 = PI / 30.0;
const LITRES_PER_HOUR: f64 = 0.001 / 3600.0;

fn read(pgn: u32, payload: &[u8]) -> Decoded<'_> {
    decode(pgn, payload).unwrap_or_else(|| panic!("{pgn} is not defined"))
}

fn value<'a>(decoded: &Decoded<'a>, id: &str, repetition: usize) -> Value<'a> {
    decoded
        .fields
        .iter()
        .find(|f| f.info.id == id && f.repetition == repetition)
        .unwrap_or_else(|| panic!("{} has no {id}", decoded.definition.id))
        .value
        .clone()
}

fn number(pgn: u32, payload: &[u8], id: &str) -> f64 {
    match value(&read(pgn, payload), id, 0) {
        Value::Number(n) => n,
        other => panic!("{pgn} {id}: {other:?}"),
    }
}

fn near(got: f64, wanted: f64) {
    assert!(
        (got - wanted).abs() <= wanted.abs() * 1e-6 + 1e-6,
        "{got} is not {wanted}"
    );
}

#[test]
fn every_message_of_the_issue_is_read_in_si_units_and_has_a_message() {
    // Criterion 3.
    let cases: &[(u32, &[u8], &str, f64)] = &[
        (
            61443,
            &[0xff, 0xff, 80, 0xff, 0xff, 0xff, 0xff, 0xff],
            "engineLoadAtCurrentSpeed",
            0.8,
        ),
        (
            61444,
            &[0xf0, 125, 150, 0x40, 0x1f, 0xff, 0xff, 100],
            "engineRpm",
            1000.0 * RPM,
        ),
        (
            61444,
            &[0xf0, 125, 150, 0x40, 0x1f, 0xff, 0xff, 100],
            "actualEnginePercentTorque",
            0.25,
        ),
        (
            64776,
            &[0x80, 0x0c, 0xcd, 0x6c, 0xff, 0xff, 0x65, 0x2d],
            "engineOilViscosity",
            0.05,
        ),
        (
            64776,
            &[0x80, 0x0c, 0xcd, 0x6c, 0xff, 0xff, 0x65, 0x2d],
            "engineOilDensity",
            27_853.0 * 3.051_757_81e-5 * 1000.0,
        ),
        (
            64946,
            &[6, 0, 0, 0, 1, 2, 0xb9, 0x0c],
            "aftertreatment1DieselParticulateFilterDifferentialPressure",
            51_300.0,
        ),
        (
            65188,
            &[0xff, 0xff, 0xff, 0xff, 0x40, 0x7d, 0xff, 0xff],
            "engineExhaustGasRecirculation1DifferentialPressure",
            500.0,
        ),
        (
            65201,
            &[0x20, 0x03, 0, 0, 100, 0, 0, 0],
            "totalEcuDistance",
            100_000.0,
        ),
        (
            65201,
            &[0x20, 0x03, 0, 0, 100, 0, 0, 0],
            "totalEcuRunTime",
            18_000.0,
        ),
        (
            65214,
            &[0x20, 0x03, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
            "engineRatedPower",
            400_000.0,
        ),
        (
            65253,
            &[0x7e, 0xc4, 0x03, 0, 0x40, 0xe2, 0x01, 0],
            "engineTotalHoursOfOperation",
            246_910.0 * 180.0,
        ),
        (
            65253,
            &[0x7e, 0xc4, 0x03, 0, 0x40, 0xe2, 0x01, 0],
            "engineTotalRevolutions",
            123_456.0 * 1000.0 * 2.0 * PI,
        ),
        (
            65262,
            &[0x5a, 0, 0xa0, 0x2e, 0xff, 0xff, 0xff, 0xff],
            "engineCoolantTemp",
            323.15,
        ),
        (
            65262,
            &[0x5a, 0, 0xa0, 0x2e, 0xff, 0xff, 0xff, 0xff],
            "engineOilTemp",
            373.15,
        ),
        (
            65263,
            &[0xff, 0xff, 0xff, 80, 0xff, 0xff, 0xff, 0xff],
            "engineOilPressure",
            320_000.0,
        ),
        (
            65266,
            &[0xfa, 0, 0, 5, 0xff, 0xff, 0xff, 0xff],
            "fuelRate",
            12.5 * LITRES_PER_HOUR,
        ),
        (
            65269,
            &[200, 0xe0, 0x24, 0x40, 0x24, 60, 0x60, 0x24],
            "barometricPressure",
            100_000.0,
        ),
        (
            65270,
            &[0xff, 0xff, 100, 0xff, 0xff, 0xff, 0xff, 0xff],
            "intakeManifoldTemp",
            333.15,
        ),
        (
            65271,
            &[0xff, 0xff, 0xff, 0xff, 0x18, 0x01, 0x0e, 0x01],
            "batteryVoltage",
            14.0,
        ),
        (
            65272,
            &[0xff, 0xff, 0xff, 20, 0xff, 0xff, 0xff, 0xff],
            "transmission1OilPressure",
            320_000.0,
        ),
        (
            65276,
            &[0xff, 60, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
            "fuelLevel1",
            0.24,
        ),
    ];
    for (pgn, payload, id, wanted) in cases {
        near(number(*pgn, payload, id), *wanted);
        assert!(
            matches!(typed(*pgn, payload), Some(Typed::Message(_))),
            "{pgn}"
        );
    }
    assert!(matches!(typed(65226, &[0; 8]), Some(Typed::Message(_))));
}

#[test]
fn the_fields_canboat_leaves_reserved_are_named() {
    // Criterion 7.
    let ambient = [200, 0xe0, 0x24, 0x40, 0x24, 60, 0x60, 0x24];
    for (id, wanted) in [
        ("cabTemperature", 295.15),
        ("ambientAirTemperature", 290.15),
        ("airInletTemperature", 293.15),
        ("roadSurfaceTemperature", 291.15),
    ] {
        near(number(65269, &ambient, id), wanted);
    }
    let electrical = [0xff, 0xff, 0xff, 0xff, 0x18, 0x01, 0x0e, 0x01];
    near(
        number(65271, &electrical, "keyswitchBatteryPotential"),
        13.5,
    );
}

#[test]
fn the_current_and_charging_fields_are_named() {
    // Criterion 7: +10 A net at the battery, 60 A from the alternator, 14.4 V.
    let payload = [135, 60, 0x20, 0x01, 0xff, 0xff, 0xff, 0xff];
    near(number(65271, &payload, "netBatteryCurrent"), 10.0);
    near(number(65271, &payload, "alternatorCurrent"), 60.0);
    near(number(65271, &payload, "chargingSystemPotential"), 14.4);
    // The ends of the current fields: a discharge of 125 A, and a charge of 125 A.
    near(number(65271, &[0; 8], "netBatteryCurrent"), -125.0);
    near(number(65271, &[0xfa; 8], "netBatteryCurrent"), 125.0);
    near(number(65271, &[0xfa; 8], "alternatorCurrent"), 250.0);
    // Criterion 4: not available is not 130 A or 3277 V.
    let none = read(65271, &[0xff; 8]);
    for id in [
        "netBatteryCurrent",
        "alternatorCurrent",
        "chargingSystemPotential",
    ] {
        assert_eq!(value(&none, id, 0), Value::Unknown, "{id}");
    }
}

#[test]
fn fuel_economy_is_metres_per_cubic_metre() {
    // Criterion 8: 2.5 km/L.
    let payload = [0xff, 0xff, 0, 5, 0, 5, 0xff, 0xff];
    near(number(65266, &payload, "instantaneousFuelEconomy"), 2.5e6);
    near(number(65266, &payload, "averageFuelEconomy"), 2.5e6);
}

#[test]
fn a_top_byte_from_fb_up_is_no_value() {
    // Criterion 4.
    for (byte, wanted) in [
        (0xff, Value::Unknown),
        (0xfe, Value::OutOfRange),
        (0xfd, Value::Reserved),
        (0xfb, Value::Reserved),
    ] {
        let one = [byte, 0xff, 0x00, byte, 0xff, 0xff, 0xff, 0xff];
        let decoded = read(65262, &one);
        assert_eq!(value(&decoded, "engineCoolantTemp", 0), wanted, "{byte:#x}");
        assert_eq!(value(&decoded, "engineOilTemp", 0), wanted, "{byte:#x} 00");
    }
    near(
        number(65262, &[0xfa; 8], "engineCoolantTemp"),
        250.0 + 233.15,
    );
    near(
        number(
            65262,
            &[0xff, 0xff, 0xff, 0xfa, 0xff, 0xff, 0xff, 0xff],
            "engineOilTemp",
        ),
        64_255.0 / 32.0 + 0.15,
    );
    let hours = read(65253, &[0, 0, 0, 0xfb, 0, 0, 0, 0xfe]);
    assert_eq!(
        value(&hours, "engineTotalHoursOfOperation", 0),
        Value::Reserved
    );
    assert_eq!(
        value(&hours, "engineTotalRevolutions", 0),
        Value::OutOfRange
    );
}

#[test]
fn park_is_a_gear_and_a_source_address_is_no_measurement() {
    // Criterion 4: canboat's range of a gear reaches 126, sent as 0xFB.
    let gears = [0xfb, 0xff, 0xff, 0xfb, 0xff, 0xff, 0xff, 0xff];
    for id in ["transmissionSelectedGear", "transmissionCurrentGear"] {
        near(number(61445, &gears, id), 126.0);
    }
    let engine = [0xff, 0xff, 0xff, 0xff, 0xff, 0xfb, 0xff, 0xff];
    near(
        number(
            61444,
            &engine,
            "sourceAddressOfControllingDeviceForEngineControl",
        ),
        251.0,
    );
}

#[test]
fn a_short_field_has_an_error_code_too() {
    // Criterion 4: a 4-bit measurement and a 2-bit state.
    let torque = [0xef, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff];
    let id = "actualEnginePercentTorqueHighResolution";
    assert_eq!(value(&read(61444, &torque), id, 0), Value::OutOfRange);
    let gearbox = [0b1111_1110, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff];
    let state = value(&read(61442, &gearbox), "transmissionDrivelineEngaged", 0);
    assert_eq!(state, Value::OutOfRange);
}

#[test]
fn a_group_function_reads_no_value_the_same_way() {
    // Criterion 4: a command (function 1) for PGN 65262 whose third field, the oil temperature,
    // is `05 FE`.
    let payload = [1, 0xee, 0xfe, 0x00, 0xf8, 1, 3, 0x05, 0xfe];
    let command = read(126_208, &payload);
    assert_eq!(value(&command, "engineOilTemp", 0), Value::OutOfRange);
}

fn given<'a>(id: &'a str, repetition: usize, value: Value<'a>) -> FieldValue<'a> {
    FieldValue {
        id,
        repetition,
        inner: 0,
        value,
    }
}

fn definition(pgn: u32) -> &'static ingest::n2k::pgn::Definition {
    all_definitions()
        .iter()
        .find(|d| d.pgn == pgn)
        .unwrap_or_else(|| panic!("{pgn} is not defined"))
}

#[test]
fn the_encoder_writes_no_value_as_ones_and_refuses_the_band() {
    // Criterion 5.
    let engine = definition(65262);
    let payload = encode(engine, &[]).expect("all unknown");
    assert_eq!(payload, [0xff; 8]);
    let hot = encode(engine, &[given("engineOilTemp", 0, Value::Number(2040.0))]);
    assert_eq!(hot, Err(EncodeError::Range("engineOilTemp")));
    let failed = encode(engine, &[given("engineOilTemp", 0, Value::OutOfRange)]).expect("an error");
    assert_eq!(
        value(&read(65262, &failed), "engineOilTemp", 0),
        Value::OutOfRange
    );
}

fn spn(decoded: &Decoded<'_>, repetition: usize) -> Value<'static> {
    match value(decoded, "spn", repetition) {
        Value::Code(code) => Value::Code(code),
        Value::Refused(why) => Value::Refused(why),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_fault_code_has_its_whole_number_and_name() {
    // Criterion 6.
    let one = read(65226, &[0x00, 0xff, 0x64, 0x00, 0x03, 0x01, 0xc8, 0x00]);
    assert_eq!(spn(&one, 0), Value::Code(100));
    let field = one
        .fields
        .iter()
        .find(|f| f.info.id == "spn")
        .expect("an SPN");
    assert_eq!(one.name(field), Some("Engine Oil Pressure"));
    assert_eq!(value(&one, "fmi", 0), Value::Number(3.0));
    assert_eq!(value(&one, "oc", 0), Value::Number(1.0));
    assert!(
        one.fields
            .iter()
            .all(|f| f.repetition == 0 && f.info.id != "spnHigh")
    );

    // The three high bits of the SPN sit above the failure mode.
    let high = read(65226, &[0, 0xff, 0x00, 0x00, 0xa2, 0x01, 0xff, 0xff]);
    assert_eq!(spn(&high, 0), Value::Code(5 << 16));
    assert_eq!(value(&high, "fmi", 0), Value::Number(2.0));
}

#[test]
fn a_fault_code_of_the_older_layout_has_no_number() {
    // Criterion 6.
    let old = read(65226, &[0, 0xff, 0x64, 0x00, 0x03, 0x81, 0xff, 0xff]);
    assert_eq!(spn(&old, 0), Value::Refused(Refusal::Reference));
    assert_eq!(value(&old, "fmi", 0), Value::Number(3.0));
    assert_eq!(value(&old, "cm", 0), Value::Number(1.0));
}

#[test]
fn every_fault_code_of_a_long_payload_is_read_and_written_back() {
    // Criteria 5 and 6.
    let payload = [0, 0xff, 0x64, 0x00, 0x03, 0x01, 0x6e, 0x00, 0xa0, 0x02];
    let two = read(65226, &payload);
    assert_eq!(spn(&two, 0), Value::Code(100));
    assert_eq!(spn(&two, 1), Value::Code((5 << 16) + 110));

    let written = encode(
        definition(65226),
        &[
            given("spn", 0, Value::Code(100)),
            given("fmi", 0, Value::Number(3.0)),
            given("oc", 0, Value::Number(1.0)),
            given("cm", 0, Value::Number(0.0)),
            given("spn", 1, Value::Code((5 << 16) + 110)),
            given("fmi", 1, Value::Number(0.0)),
            given("oc", 1, Value::Number(2.0)),
            given("cm", 1, Value::Number(0.0)),
        ],
    )
    .expect("two codes");
    let part = encode(
        definition(65226),
        &[given("spnHigh", 0, Value::Number(1.0))],
    );
    assert_eq!(part, Err(EncodeError::NoSuchField("spnHigh".to_owned())));
    let back = read(65226, &written);
    assert_eq!(spn(&back, 1), Value::Code((5 << 16) + 110));
    assert_eq!(value(&back, "oc", 1), Value::Number(2.0));
}

/// The J1939 messages of canboat's analyzer test inputs, in both forms they are written in.
fn recorded() -> Vec<(u32, Vec<u8>)> {
    let folder = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../third-party-data/nmea2000/canboat/analyzer/tests"
    );
    let bytes = |parts: &[&str]| -> Option<Vec<u8>> {
        parts
            .iter()
            .map(|p| u8::from_str_radix(p, 16).ok())
            .collect()
    };
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).expect("the recordings") {
        let path = entry.expect("an entry").path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if !(name.contains("j1939") && name.ends_with(".in")) {
            continue;
        }
        for line in std::fs::read_to_string(&path).expect("text").lines() {
            let words: Vec<&str> = line.split_whitespace().collect();
            let message = match words.as_slice() {
                // `can0  18FEEE00   [8]  5A 00 ...`
                [bus, id, _, data @ ..] if bus.starts_with("can") => u32::from_str_radix(id, 16)
                    .ok()
                    .map(|id| (id >> 8) & 0x3_ffff)
                    .zip(bytes(data)),
                // `time,priority,pgn,source,destination,length,b0,...`
                _ => {
                    let parts: Vec<&str> = line.trim().split(',').collect();
                    parts
                        .get(2)
                        .and_then(|p| p.parse().ok())
                        .zip(parts.get(6..).and_then(bytes))
                }
            };
            found.extend(message);
        }
    }
    found
}

#[test]
fn the_recorded_messages_decode() {
    // Criterion 9.
    let messages = recorded();
    let ours = |pgn: u32| (61_442..61_500).contains(&pgn) || (64_700..65_280).contains(&pgn);
    let mut read_back = 0;
    for (pgn, payload) in messages.iter().filter(|(pgn, _)| ours(*pgn)) {
        let decoded = read(*pgn, payload);
        assert!(!decoded.fields.is_empty(), "{pgn} {payload:02x?}");
        read_back += 1;
    }
    assert!(read_back > 800, "{read_back}");
    // `fc,fd,ff,ff,ff,ff,fe,ff`: a sensor's codes, not 212 and 213 degrees.
    let sentinels = [0xfc, 0xfd, 0xff, 0xff, 0xff, 0xff, 0xfe, 0xff];
    assert!(messages.contains(&(65262, sentinels.to_vec())));
    let engine = read(65262, &sentinels);
    assert_eq!(value(&engine, "engineCoolantTemp", 0), Value::Reserved);
    assert_eq!(value(&engine, "engineFuelTemp", 0), Value::Reserved);
}

#[test]
fn every_fault_code_of_a_broadcast_through_a_gateway_is_read() {
    // SPEC-0192, criterion 8: two lamp bytes and three codes are 14 bytes, two data frames.
    let lines = [
        "17:33:21.000 R 1CECFF00 20 0E 00 02 FF CA FE 00",
        "17:33:21.050 R 1CEBFF00 01 04 FF 64 00 01 01 6E",
        "17:33:21.100 R 1CEBFF00 02 00 03 01 BE 00 02 01",
    ];
    let mut reader = GatewayReader::new(GatewayFormat::YachtDevicesRaw, Limits::default(), is_fast);
    let messages: Vec<_> = lines
        .iter()
        .zip(0u64..)
        .filter_map(|(line, n)| reader.line(Duration::from_millis(50 * n), line.as_bytes()))
        .collect();
    let [message] = messages.as_slice() else {
        panic!("{messages:?}");
    };
    assert_eq!((message.pgn, message.source), (65226, 0));
    let faults = read(message.pgn, &message.data);
    let codes: Vec<_> = (0..3)
        .map(|i| (spn(&faults, i), value(&faults, "fmi", i)))
        .collect();
    assert_eq!(
        codes,
        [
            (Value::Code(100), Value::Number(1.0)),
            (Value::Code(110), Value::Number(3.0)),
            (Value::Code(190), Value::Number(2.0)),
        ]
    );
}
