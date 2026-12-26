//! Tests for SPEC-0035. Payloads are built from the vendored layouts (`pgn::definitions`), never from a
//! second copy of them.

use super::*;
use crate::n2k::typed::tests::hand_written;
use crate::n2k::typed::tests::{blank, code, info, near, set, unknown};
use crate::n2k::typed::{Typed, typed};

const OBSOLETE: u32 = 130310;
const ENVIRONMENT: u32 = 130311;
const TEMPERATURE: u32 = 130312;
const HUMIDITY: u32 = 130313;
const PRESSURE: u32 = 130314;
const EXTENDED: u32 = 130316;

fn environment(p: &[u8]) -> Environment {
    match typed(ENVIRONMENT, p) {
        Some(Typed::Environment(v)) => v,
        other => panic!("expected 130311, got {other:?}"),
    }
}

fn obsolete(p: &[u8]) -> EnvironmentObsolete {
    match typed(OBSOLETE, p) {
        Some(Typed::EnvironmentObsolete(v)) => v,
        other => panic!("expected 130310, got {other:?}"),
    }
}

fn temperature(p: &[u8]) -> Temperature {
    match typed(TEMPERATURE, p) {
        Some(Typed::Temperature(v)) => v,
        other => panic!("expected 130312, got {other:?}"),
    }
}

fn humidity(p: &[u8]) -> Humidity {
    match typed(HUMIDITY, p) {
        Some(Typed::Humidity(v)) => v,
        other => panic!("expected 130313, got {other:?}"),
    }
}

fn pressure(p: &[u8]) -> Pressure {
    match typed(PRESSURE, p) {
        Some(Typed::Pressure(v)) => v,
        other => panic!("expected 130314, got {other:?}"),
    }
}

fn extended(p: &[u8]) -> TemperatureExtended {
    match typed(EXTENDED, p) {
        Some(Typed::TemperatureExtended(v)) => v,
        other => panic!("expected 130316, got {other:?}"),
    }
}

/// Sets a field to the raw value the database says is out of range.
fn out_of_range(payload: &mut [u8], pgn: u32, id: &str) {
    let raw = info(pgn, id).out_of_range.expect("an out-of-range value");
    code(payload, pgn, id, raw as u64);
}

/// Sets a field to the raw value the database says is reserved.
fn reserved(payload: &mut [u8], pgn: u32, id: &str) {
    let raw = info(pgn, id).reserved.expect("a reserved value");
    code(payload, pgn, id, raw as u64);
}

// ---- criterion 1

#[test]
fn each_pgn_gives_its_own_variant() {
    assert!(matches!(
        typed(OBSOLETE, &[0; 8]),
        Some(Typed::EnvironmentObsolete(_))
    ));
    assert!(matches!(
        typed(ENVIRONMENT, &[0; 8]),
        Some(Typed::Environment(_))
    ));
    assert!(matches!(
        typed(TEMPERATURE, &[0; 8]),
        Some(Typed::Temperature(_))
    ));
    assert!(matches!(typed(HUMIDITY, &[0; 8]), Some(Typed::Humidity(_))));
    assert!(matches!(typed(PRESSURE, &[0; 8]), Some(Typed::Pressure(_))));
    assert!(matches!(
        typed(EXTENDED, &[0; 8]),
        Some(Typed::TemperatureExtended(_))
    ));
    // The neighbours are not in the table.
    for pgn in [130309, 130315, 130317, 130319] {
        assert_eq!(hand_written(pgn, &[0; 8]), None, "{pgn}");
    }
}

// ---- criteria 2 to 7

#[test]
fn the_environment_message() {
    let mut p = blank(8);
    code(&mut p, ENVIRONMENT, "temperatureSource", 1);
    set(&mut p, ENVIRONMENT, "temperature", 288.15);
    code(&mut p, ENVIRONMENT, "humiditySource", 0);
    set(&mut p, ENVIRONMENT, "humidity", 55.2);
    set(&mut p, ENVIRONMENT, "atmosphericPressure", 101_300.0);
    let v = environment(&p);
    assert_eq!(v.temperature_source, Some(TemperatureSource::Outside));
    assert!(near(v.temperature.unwrap(), 288.15));
    assert_eq!(v.humidity_source, Some(HumiditySource::Inside));
    assert!(near(v.humidity.unwrap(), 0.552));
    assert!(near(v.pressure.unwrap(), 101_300.0));
}

#[test]
fn the_obsolete_environment_message() {
    let mut p = blank(8);
    set(&mut p, OBSOLETE, "waterTemperature", 285.15);
    set(&mut p, OBSOLETE, "outsideAmbientAirTemperature", 291.65);
    set(&mut p, OBSOLETE, "atmosphericPressure", 99_900.0);
    let v = obsolete(&p);
    assert!(near(v.water_temperature.unwrap(), 285.15));
    assert!(near(v.air_temperature.unwrap(), 291.65));
    assert!(near(v.pressure.unwrap(), 99_900.0));
}

#[test]
fn a_temperature() {
    let mut p = blank(8);
    set(&mut p, TEMPERATURE, "instance", 3.0);
    code(&mut p, TEMPERATURE, "source", 2);
    set(&mut p, TEMPERATURE, "actualTemperature", 293.15);
    set(&mut p, TEMPERATURE, "setTemperature", 295.15);
    let v = temperature(&p);
    assert_eq!(v.instance, Some(3));
    assert_eq!(v.source, Some(TemperatureSource::Inside));
    assert!(near(v.actual.unwrap(), 293.15));
    assert!(near(v.set.unwrap(), 295.15));
    // No set point: the actual value is still there.
    unknown(&mut p, TEMPERATURE, "setTemperature");
    let v = temperature(&p);
    assert_eq!(v.set, None);
    assert!(near(v.actual.unwrap(), 293.15));
}

#[test]
fn a_humidity() {
    let mut p = blank(8);
    set(&mut p, HUMIDITY, "instance", 1.0);
    code(&mut p, HUMIDITY, "source", 1);
    set(&mut p, HUMIDITY, "actualHumidity", 71.5);
    set(&mut p, HUMIDITY, "setHumidity", 40.0);
    let v = humidity(&p);
    assert_eq!(v.instance, Some(1));
    assert_eq!(v.source, Some(HumiditySource::Outside));
    assert!(near(v.actual.unwrap(), 0.715));
    assert!(near(v.set.unwrap(), 0.4));
}

#[test]
fn a_pressure() {
    let mut p = blank(8);
    set(&mut p, PRESSURE, "instance", 2.0);
    code(&mut p, PRESSURE, "source", 7);
    set(&mut p, PRESSURE, "pressure", 250_000.5);
    let v = pressure(&p);
    assert_eq!(v.instance, Some(2));
    assert_eq!(v.source, Some(PressureSource::Oil));
    assert!(near(v.pressure.unwrap(), 250_000.5));
    // A pressure below the atmosphere, such as a vacuum gauge, is kept (Decision 3).
    set(&mut p, PRESSURE, "pressure", -500.0);
    assert!(near(pressure(&p).pressure.unwrap(), -500.0));
}

#[test]
fn an_extended_range_temperature() {
    let mut p = blank(8);
    set(&mut p, EXTENDED, "instance", 4.0);
    code(&mut p, EXTENDED, "source", 14);
    set(&mut p, EXTENDED, "temperature", 673.123);
    set(&mut p, EXTENDED, "setTemperature", 300.1);
    let v = extended(&p);
    assert_eq!(v.instance, Some(4));
    assert_eq!(v.source, Some(TemperatureSource::ExhaustGas));
    assert!(near(v.temperature.unwrap(), 673.123));
    assert!(near(v.set.unwrap(), 300.1));
}

// ---- criterion 8

#[test]
fn every_source_code_has_its_name() {
    use TemperatureSource::*;
    let temperature = [
        Sea,
        Outside,
        Inside,
        EngineRoom,
        MainCabin,
        LiveWell,
        BaitWell,
        Refrigeration,
        HeatingSystem,
        DewPoint,
        ApparentWindChill,
        TheoreticalWindChill,
        HeatIndex,
        Freezer,
        ExhaustGas,
        ShaftSeal,
    ];
    for (code, name) in temperature.into_iter().enumerate() {
        assert_eq!(
            TemperatureSource::from_code(code as u64),
            Some(name),
            "{code}"
        );
    }
    assert_eq!(TemperatureSource::from_code(16), None);
    assert_eq!(TemperatureSource::from_code(63), None);
    assert_eq!(TemperatureSource::from_code(255), None);

    assert_eq!(HumiditySource::from_code(0), Some(HumiditySource::Inside));
    assert_eq!(HumiditySource::from_code(1), Some(HumiditySource::Outside));
    assert_eq!(HumiditySource::from_code(2), None);
    assert_eq!(HumiditySource::from_code(3), None);

    use PressureSource::*;
    let pressure = [
        Atmospheric,
        Water,
        Steam,
        CompressedAir,
        Hydraulic,
        Filter,
        AltimeterSetting,
        Oil,
        Fuel,
    ];
    for (code, name) in pressure.into_iter().enumerate() {
        assert_eq!(PressureSource::from_code(code as u64), Some(name), "{code}");
    }
    assert_eq!(PressureSource::from_code(9), None);
    assert_eq!(PressureSource::from_code(255), None);
}

#[test]
fn a_source_code_outside_the_table_or_unknown_is_absent_in_the_message() {
    let mut p = blank(8);
    set(&mut p, TEMPERATURE, "actualTemperature", 290.0);
    code(&mut p, TEMPERATURE, "source", 200);
    let v = temperature(&p);
    assert_eq!(v.source, None);
    assert!(near(v.actual.unwrap(), 290.0), "the value is kept");
    unknown(&mut p, TEMPERATURE, "source");
    assert_eq!(temperature(&p).source, None);

    let mut p = blank(8);
    code(&mut p, ENVIRONMENT, "temperatureSource", 40);
    code(&mut p, ENVIRONMENT, "humiditySource", 2);
    let v = environment(&p);
    assert_eq!((v.temperature_source, v.humidity_source), (None, None));
    code(&mut p, PRESSURE, "source", 99);
    assert_eq!(pressure(&p).source, None);
}

// ---- criterion 9

/// Every quantity of every PGN: (pgn, field).
const QUANTITIES: [(u32, &str); 16] = [
    (OBSOLETE, "waterTemperature"),
    (OBSOLETE, "outsideAmbientAirTemperature"),
    (OBSOLETE, "atmosphericPressure"),
    (ENVIRONMENT, "temperature"),
    (ENVIRONMENT, "humidity"),
    (ENVIRONMENT, "atmosphericPressure"),
    (TEMPERATURE, "actualTemperature"),
    (TEMPERATURE, "setTemperature"),
    (HUMIDITY, "actualHumidity"),
    (HUMIDITY, "setHumidity"),
    (PRESSURE, "pressure"),
    (EXTENDED, "temperature"),
    (EXTENDED, "setTemperature"),
    (TEMPERATURE, "instance"),
    (HUMIDITY, "instance"),
    (EXTENDED, "instance"),
];

/// The quantities of a decoded message in the order of `QUANTITIES`.
fn quantities(pgn: u32, p: &[u8]) -> Vec<(&'static str, Option<f64>)> {
    match typed(pgn, p).expect("a typed message") {
        Typed::EnvironmentObsolete(v) => vec![
            ("waterTemperature", v.water_temperature),
            ("outsideAmbientAirTemperature", v.air_temperature),
            ("atmosphericPressure", v.pressure),
        ],
        Typed::Environment(v) => vec![
            ("temperature", v.temperature),
            ("humidity", v.humidity),
            ("atmosphericPressure", v.pressure),
        ],
        Typed::Temperature(v) => vec![
            ("actualTemperature", v.actual),
            ("setTemperature", v.set),
            ("instance", v.instance.map(f64::from)),
        ],
        Typed::Humidity(v) => vec![
            ("actualHumidity", v.actual),
            ("setHumidity", v.set),
            ("instance", v.instance.map(f64::from)),
        ],
        Typed::Pressure(v) => vec![
            ("pressure", v.pressure),
            ("instance", v.instance.map(f64::from)),
        ],
        Typed::TemperatureExtended(v) => vec![
            ("temperature", v.temperature),
            ("setTemperature", v.set),
            ("instance", v.instance.map(f64::from)),
        ],
        other => panic!("not an environment message: {other:?}"),
    }
}

/// A payload with every quantity of the PGN set to a value in range.
fn filled(pgn: u32) -> Vec<u8> {
    let mut p = blank(8);
    for (number, id) in QUANTITIES.into_iter().filter(|(n, _)| *n == pgn) {
        let value = if id == "instance" {
            7.0
        } else if id.to_lowercase().contains("humidity") {
            50.0
        } else {
            290.0
        };
        set(&mut p, number, id, value);
    }
    p
}

#[test]
fn unknown_out_of_range_and_reserved_quantities_are_absent() {
    for (pgn, id) in QUANTITIES {
        let base = quantities(pgn, &filled(pgn));
        assert!(
            base.iter().all(|(_, v)| v.is_some()),
            "{pgn}: the filled payload has every quantity: {base:?}"
        );
        for (what, apply) in [
            ("unknown", unknown as fn(&mut [u8], u32, &str)),
            ("out of range", out_of_range),
            ("reserved", reserved),
        ] {
            let mut p = filled(pgn);
            apply(&mut p, pgn, id);
            let got = quantities(pgn, &p);
            for ((name, value), (_, was)) in got.iter().zip(&base) {
                if *name == id {
                    assert_eq!(*value, None, "{pgn} {id} {what}");
                } else {
                    assert_eq!(
                        value, was,
                        "{pgn} {name} must not change when {id} is {what}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_short_payload_has_absent_fields() {
    for pgn in [
        OBSOLETE,
        ENVIRONMENT,
        TEMPERATURE,
        HUMIDITY,
        PRESSURE,
        EXTENDED,
    ] {
        let full = filled(pgn);
        // Nothing at all, and only the sequence id.
        for len in [0, 1] {
            let got = quantities(pgn, &full[..len]);
            assert!(
                got.iter().all(|(_, v)| v.is_none()),
                "{pgn} with {len} bytes: {got:?}"
            );
        }
    }
    // The fields that are complete are kept and the others are absent.
    let full = filled(TEMPERATURE);
    let v = temperature(&full[..5]);
    assert_eq!(v.instance, Some(7));
    assert!(v.actual.is_some());
    assert_eq!(v.set, None);
}

// ---- criterion 10

#[test]
fn a_humidity_must_be_between_zero_and_a_hundred_percent() {
    let with = |percent: f64| {
        let mut p = blank(8);
        set(&mut p, HUMIDITY, "actualHumidity", percent);
        humidity(&p).actual
    };
    assert_eq!(with(0.0), Some(0.0));
    assert!(near(with(0.004).unwrap(), 0.00004));
    // 100 percent is raw 25000: the product of the step and the count is not exact, and the limit is kept.
    assert_eq!(with(100.0), Some(1.0));
    assert_eq!(with(100.004), None);
    assert_eq!(with(-0.004), None);
    assert_eq!(with(131.0), None);
    assert_eq!(with(-131.0), None);

    // The same limits in 130311 and for the set point.
    let mut p = blank(8);
    set(&mut p, ENVIRONMENT, "humidity", 100.0);
    assert_eq!(environment(&p).humidity, Some(1.0));
    set(&mut p, ENVIRONMENT, "humidity", 100.004);
    assert_eq!(environment(&p).humidity, None);
    let mut p = blank(8);
    set(&mut p, HUMIDITY, "setHumidity", 100.0);
    assert_eq!(humidity(&p).set, Some(1.0));
    set(&mut p, HUMIDITY, "setHumidity", -0.004);
    assert_eq!(humidity(&p).set, None);
}

// ---- criterion 11

#[test]
fn a_value_is_kept_whatever_its_source() {
    for source in [0u64, 1, 3, 9, 14] {
        let mut p = blank(8);
        set(&mut p, TEMPERATURE, "actualTemperature", 281.0);
        code(&mut p, TEMPERATURE, "source", source);
        assert!(near(temperature(&p).actual.unwrap(), 281.0), "{source}");
    }
}
