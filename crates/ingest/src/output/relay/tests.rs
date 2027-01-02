//! Tests for SPEC-0160: what is written, read back.

use std::time::Duration;

use geodesy::{Angle, Position};

use super::*;
use crate::mapping::Origin;
use crate::mapping::n2k::Mapper;
use crate::n2k::Message;
use crate::output::{Notice, OutputPolicy};
use crate::receive::receive;
use engine_api::{Monotonic, Value as Said};
use navcore::store::Report;

fn values() -> [RelayValue; 9] {
    let angle = |degrees: f64| Angle::from_degrees(degrees);
    [
        RelayValue::Position(Position::from_degrees(48.1173, -11.516_666).unwrap()),
        RelayValue::CogSog {
            course: angle(84.4),
            speed: 3.0,
        },
        RelayValue::Heading {
            angle: angle(271.5),
            magnetic: false,
        },
        RelayValue::Heading {
            angle: angle(12.0),
            magnetic: true,
        },
        RelayValue::Depth {
            below: 4.25,
            offset: Some(-1.2),
        },
        RelayValue::Speed(2.5),
        RelayValue::Wind {
            angle: angle(-40.0),
            speed: 7.0,
        },
        RelayValue::WaterTemperature(289.35),
        RelayValue::Rudder(angle(-5.0)),
    ]
}

/// Each path a value should give, with what it should read back as.
fn expected(value: RelayValue) -> Vec<(&'static str, f64)> {
    match value {
        RelayValue::Position(_) => vec![],
        RelayValue::CogSog { course, speed } => vec![
            ("navigation.courseOverGroundTrue", course.radians()),
            ("navigation.speedOverGround", speed),
        ],
        RelayValue::Heading { angle, magnetic } => vec![(
            if magnetic {
                "navigation.headingMagnetic"
            } else {
                "navigation.headingTrue"
            },
            angle.radians(),
        )],
        RelayValue::Depth { below, .. } => vec![("environment.depth.belowTransducer", below)],
        RelayValue::Speed(speed) => vec![("navigation.speedThroughWater", speed)],
        RelayValue::Wind { angle, speed } => vec![
            ("environment.wind.angleApparent", angle.radians()),
            ("environment.wind.speedApparent", speed),
        ],
        RelayValue::WaterTemperature(kelvin) => vec![("environment.water.temperature", kelvin)],
        RelayValue::Rudder(angle) => vec![("steering.rudderAngle", angle.radians())],
        // Checked apart: these name an engine.
        RelayValue::EngineRapid { .. }
        | RelayValue::EngineDynamic(_)
        | RelayValue::Transmission(_) => vec![],
    }
}

fn check(value: RelayValue, said: &[(String, Said)], what: &str) {
    for (path, wanted) in expected(value) {
        let got = said.iter().find(|(p, _)| p == path);
        let Some((_, Said::Number(got))) = got else {
            panic!("{what}: no {path} in {said:?}");
        };
        // The wire is coarser than the value; knots to a tenth are the coarsest.
        let turn = core::f64::consts::TAU;
        let difference = (got - wanted).rem_euclid(turn);
        let difference = difference.min(turn - difference);
        assert!(
            difference < 0.03 || (got - wanted).abs() < 0.03,
            "{what} {path}: {got} {wanted}"
        );
    }
    if let RelayValue::Position(wanted) = value {
        let Some((_, Said::Position(got))) = said.iter().find(|(p, _)| p == "navigation.position")
        else {
            panic!("{what}: no position");
        };
        assert!((got.latitude_degrees() - wanted.latitude_degrees()).abs() < 1e-5);
        assert!((got.longitude_degrees() - wanted.longitude_degrees()).abs() < 1e-5);
    }
}

fn guard(kinds: &[RelayKind]) -> OutputGuard {
    let mut guard = OutputGuard::new(OutputPolicy::default()).unwrap();
    for &kind in kinds {
        guard.set_enabled(Duration::ZERO, OutputKind::Relay(kind), true);
    }
    guard
}

#[test]
fn a_sentence_reads_back_as_the_value_it_was_written_from() {
    for value in values() {
        let outcome = guard(&[value.kind()]).submit_relay(
            Duration::from_secs(1),
            Protocol::Nmea0183,
            Duration::ZERO,
            value,
        );
        let Decision::Send(sentence) = outcome.decision else {
            panic!("{value:?}: {outcome:?}");
        };
        let read = receive(sentence.as_str().as_bytes(), &Origin::new("out"));
        let Ok(statements) = read else {
            panic!("{}: not read", sentence.as_str());
        };
        let said: Vec<(String, Said)> = statements
            .into_iter()
            .filter_map(|s| match s.content {
                engine_api::Content::Value { path, value, .. } => {
                    Some((path.as_str().to_owned(), value))
                }
                engine_api::Content::NoValidData { .. } | engine_api::Content::Record(_) => None,
            })
            .collect();
        check(value, &said, sentence.as_str());
    }
}

#[test]
fn a_message_reads_back_as_the_value_it_was_written_from() {
    for value in values() {
        let outcome = guard(&[value.kind()]).submit_relay(
            Duration::from_secs(1),
            Protocol::Nmea2000,
            Duration::ZERO,
            value,
        );
        let Decision::Message(out) = outcome.decision else {
            panic!("{value:?}: {outcome:?}");
        };
        let message = Message {
            priority: out.priority(),
            pgn: out.pgn(),
            source: 1,
            destination: None,
            time: None,
            data: out.data().to_vec(),
        };
        let said: Vec<(String, Said)> = Mapper::new(Origin::new("bus"))
            .entries(&message, Monotonic::ZERO)
            .into_iter()
            .filter_map(|e| match e.report {
                Report::Value { value, .. } => Some((e.key.path.as_str().to_owned(), value)),
                Report::NoValidData => None,
            })
            .collect();
        check(value, &said, &format!("{}", out.pgn()));
    }
}

#[test]
fn nothing_is_written_for_a_kind_that_is_off_or_a_value_that_is_old() {
    let value = RelayValue::Speed(1.0);
    let at = Duration::from_secs(1);
    let off = guard(&[RelayKind::Depth]).submit_relay(at, Protocol::Nmea0183, at, value);
    assert_eq!(off.decision, Decision::Hold(Held::Disabled));
    let old = guard(&[RelayKind::Speed]).submit_relay(
        at,
        Protocol::Nmea0183,
        Duration::from_secs(3),
        value,
    );
    assert_eq!(old.decision, Decision::Hold(Held::Stale));
}

#[test]
fn a_kind_is_written_at_most_ten_times_a_second() {
    let value = RelayValue::Speed(1.0);
    let mut guard = guard(&[RelayKind::Speed]);
    let mut send = |millis| {
        guard
            .submit_relay(
                Duration::from_millis(millis),
                Protocol::Nmea0183,
                Duration::ZERO,
                value,
            )
            .decision
    };
    assert!(matches!(send(1000), Decision::Send(_)));
    assert_eq!(send(1050), Decision::Hold(Held::TooSoon));
    assert!(matches!(send(1100), Decision::Send(_)));
}

#[test]
fn a_kind_that_says_nothing_for_five_seconds_stops_once() {
    let mut guard = guard(&[RelayKind::Depth, RelayKind::Wind]);
    assert!(guard.tick(Duration::from_secs(4)).is_empty());
    let notices = guard.tick(Duration::from_secs(5));
    assert_eq!(notices.len(), 2, "{notices:?}");
    assert!(notices.iter().all(|n| matches!(n, Notice::Stopped { .. })));
    assert!(guard.tick(Duration::from_secs(6)).is_empty());
}

#[test]
fn only_heading_and_wind_are_autopilot_data() {
    for kind in RelayKind::ALL {
        let autopilot = matches!(kind, RelayKind::Heading | RelayKind::Wind);
        assert_eq!(kind.autopilot(), autopilot);
        assert_eq!(RelayKind::named(kind.name()), Some(kind));
    }
}

#[test]
fn a_relayed_kind_takes_no_bytes_from_a_caller() {
    let mut guard = guard(&[RelayKind::Speed]);
    let outcome = guard.submit(
        Duration::from_secs(1),
        OutputKind::Relay(RelayKind::Speed),
        super::super::Origin::Engine,
        Duration::ZERO,
        |_| Ok("$ECVHW,,T,,M,5.0,N,9.3,K*00".to_owned()),
    );
    assert_eq!(outcome.decision, Decision::Hold(Held::Rejected));
}

/// SPEC-0252, criteria 2 and 3.
#[test]
fn engine_values_read_back_as_they_were_written() {
    let rapid = RelayValue::EngineRapid {
        instance: 1,
        revolutions: Some(30.0),
        boost: Some(120_000.0),
    };
    let dynamic = RelayValue::EngineDynamic(EngineValues {
        instance: 1,
        oil_pressure: Some(300_000.0),
        oil_temperature: Some(350.0),
        temperature: Some(355.0),
        voltage: Some(14.2),
        fuel_rate: Some(1e-6),
        run_time: Some(7200.0),
        coolant_pressure: Some(90_000.0),
        fuel_pressure: Some(400_000.0),
        load: Some(0.4),
        torque: Some(0.3),
        warnings: 0,
    });
    for (value, wanted) in [
        (
            rapid,
            vec![("revolutions", 30.0), ("boostPressure", 120_000.0)],
        ),
        (
            dynamic,
            vec![
                ("oilPressure", 300_000.0),
                ("oilTemperature", 350.0),
                ("temperature", 355.0),
                ("alternatorVoltage", 14.2),
                ("fuel.rate", 1e-6),
                ("runTime", 7200.0),
                ("coolantPressure", 90_000.0),
                ("fuel.pressure", 400_000.0),
                ("engineLoad", 0.4),
                ("engineTorque", 0.3),
            ],
        ),
    ] {
        let outcome = guard(&[RelayKind::Engine]).submit_relay(
            Duration::from_secs(1),
            Protocol::Nmea2000,
            Duration::ZERO,
            value,
        );
        let Decision::Message(message) = outcome.decision else {
            panic!("{value:?}: {outcome:?}");
        };
        let message = Message {
            priority: message.priority(),
            pgn: message.pgn(),
            source: 1,
            destination: None,
            time: None,
            data: message.data().to_vec(),
        };
        let said = Mapper::new(Origin::new("out")).entries(&message, Monotonic::ZERO);
        for (field, number) in wanted {
            let path = format!("propulsion.engine1.{field}");
            let got = said.iter().find(|e| e.key.path.as_str() == path);
            let Some(Report::Value {
                value: Said::Number(got),
                ..
            }) = got.map(|e| e.report.clone())
            else {
                panic!("no {path} in {said:?}");
            };
            assert!(
                (got - number).abs() <= number.abs() * 0.005 + 3e-8,
                "{path}: {got} {number}"
            );
        }
    }
}

fn rapid(instance: u8) -> RelayValue {
    RelayValue::EngineRapid {
        instance,
        revolutions: Some(20.0),
        boost: None,
    }
}

fn dynamic(instance: u8) -> RelayValue {
    RelayValue::EngineDynamic(EngineValues {
        instance,
        temperature: Some(363.15),
        ..EngineValues::default()
    })
}

/// Whether the value is written at this time.
fn written(g: &mut OutputGuard, millis: u64, value: RelayValue) -> bool {
    let outcome = g.submit_relay(
        Duration::from_millis(millis),
        Protocol::Nmea2000,
        Duration::ZERO,
        value,
    );
    matches!(outcome.decision, Decision::Message(_))
}

/// SPEC-0252, criterion 2: each engine and each of the two messages is limited apart, the fast one
/// to ten times a second and the slower one to twice.
#[test]
fn each_engine_message_has_its_own_interval() {
    let mut g = guard(&[RelayKind::Engine]);
    for value in [rapid(0), rapid(1), dynamic(0), dynamic(1)] {
        assert!(written(&mut g, 1_000, value), "{value:?}");
    }
    for value in [rapid(0), rapid(1)] {
        assert!(!written(&mut g, 1_099, value), "{value:?}");
        assert!(written(&mut g, 1_100, value), "{value:?}");
    }
    for value in [dynamic(0), dynamic(1)] {
        assert!(!written(&mut g, 1_499, value), "{value:?}");
        assert!(written(&mut g, 1_500, value), "{value:?}");
    }
}

/// SPEC-0188: the true and the magnetic heading do not hold each other back.
#[test]
fn the_two_headings_are_limited_apart() {
    let mut g = guard(&[RelayKind::Heading]);
    for magnetic in [false, true] {
        let value = RelayValue::Heading {
            angle: Angle::from_degrees(10.0),
            magnetic,
        };
        assert!(written(&mut g, 1_000, value), "magnetic {magnetic}");
    }
}

/// SPEC-0252, criterion 9: a code raises the first bit, and the bit that names it when it says.
#[test]
fn fault_codes_raise_their_status_bits() {
    use engine_api::EnginePart::{Engine, Transmission};
    let code = |spn: u32, fmi: u32| spn * 32 + fmi;
    assert_eq!(engine_warnings(Engine, []), 0);
    for (spn, fmi, bit) in [
        (110, 0, 1),
        (100, 1, 2),
        (98, 18, 3),
        (94, 1, 4),
        (168, 17, 5),
        (111, 1, 6),
        (97, 16, 8),
        (167, 1, 9),
        (102, 15, 11),
        (190, 0, 12),
    ] {
        assert_eq!(
            engine_warnings(Engine, [code(spn, fmi)]),
            1 | 1 << bit,
            "{spn}"
        );
    }
    for (spn, fmi, bit) in [(177, 0, 1), (127, 1, 2), (124, 18, 3)] {
        assert_eq!(
            engine_warnings(Transmission, [code(spn, fmi)]),
            1 | 1 << bit,
            "{spn}"
        );
    }
    // A coolant sensor that is broken (FMI 3) says nothing of the temperature, nor does a code
    // of the older layout of what it is.
    assert_eq!(engine_warnings(Engine, [code(110, 3), (1 << 24) + 1]), 1);
    assert_eq!(engine_warnings(Engine, [code(110, 0), code(100, 1)]), 0b111);
}

/// SPEC-0252, criterion 9: a code whose failure says something else names no fault.
#[test]
fn a_code_of_another_failure_only_raises_the_first_bit() {
    use engine_api::EnginePart::{Engine, Transmission};
    for spn in [110, 100, 98, 94, 158, 111, 97, 167, 102, 190] {
        assert_eq!(engine_warnings(Engine, [spn * 32 + 3]), 1, "{spn}");
    }
    for spn in [177, 127, 124] {
        assert_eq!(engine_warnings(Transmission, [spn * 32 + 3]), 1, "{spn}");
    }
}
