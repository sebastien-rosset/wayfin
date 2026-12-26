//! Tests for SPEC-0159: the values added after SPEC-0092.

use std::f64::consts::PI;

use navcore::contract;

use super::*;

fn paths(p: &Payload) -> Vec<String> {
    reports(p).into_keys().collect()
}

fn assert_number(p: &Payload, path: &str, wanted: f64) {
    let got = number(&reports(p), path);
    assert!(close(got, wanted), "{path}: {got} not {wanted}");
}

#[test]
fn a_current_has_the_set_of_its_reference_and_a_drift() {
    let mut p = Payload::new(129_291);
    p.raw("setReference", 0).set("set", 1.5).set("drift", 0.8);
    assert_number(&p, "environment.current.setTrue", 1.5);
    assert_number(&p, "environment.current.drift", 0.8);
    assert_eq!(paths(&p).len(), 2);

    p.raw("setReference", 1);
    assert_number(&p, "environment.current.setMagnetic", 1.5);

    // Unknown: the drift is a speed, the set is an angle from nothing.
    p.raw("setReference", 3);
    assert_eq!(paths(&p), ["environment.current.drift"]);
}

#[test]
fn leeway_and_heave() {
    let mut leeway = Payload::new(128_000);
    leeway.set("leewayAngle", -0.1);
    assert_number(&leeway, "navigation.leewayAngle", -0.1);
    let mut heave = Payload::new(127_252);
    heave.set("heave", -0.4);
    assert_number(&heave, "environment.heave", -0.4);
    assert!(paths(&Payload::new(128_000)).is_empty());
    assert!(paths(&Payload::new(127_252)).is_empty());
}

#[test]
fn a_temperature_of_a_named_place_has_its_own_path() {
    let named = [
        (3, "environment.inside.engineRoom.temperature"),
        (4, "environment.inside.mainCabin.temperature"),
        (7, "environment.inside.refrigerator.temperature"),
        (8, "environment.inside.heating.temperature"),
        (13, "environment.inside.freezer.temperature"),
        (10, "environment.outside.apparentWindChillTemperature"),
        (11, "environment.outside.theoreticalWindChillTemperature"),
        (12, "environment.outside.heatIndexTemperature"),
    ];
    for (pgn, field) in [(130_312, "actualTemperature"), (130_316, "temperature")] {
        for (source, path) in named {
            let mut p = Payload::new(pgn);
            p.raw("source", source).set(field, 280.0);
            assert_number(&p, path, 280.0);
            assert_eq!(paths(&p).len(), 1, "{pgn} {source}");
        }
    }
}

#[test]
fn a_temperature_of_a_numbered_place_carries_its_instance() {
    let numbered = [
        (2, "environment.inside.3.temperature"),
        (5, "tanks.liveWell.3.temperature"),
        (6, "tanks.baitWell.3.temperature"),
        (14, "propulsion.engine3.exhaustTemperature"),
    ];
    for (pgn, field) in [(130_312, "actualTemperature"), (130_316, "temperature")] {
        for (source, path) in numbered {
            let mut p = Payload::new(pgn);
            p.raw("source", source).raw("instance", 3).set(field, 290.0);
            assert_number(&p, path, 290.0);
            p.raw("instance", 16);
            assert!(paths(&p).is_empty(), "{pgn} {source}");
            p.raw("instance", 255);
            assert!(paths(&p).is_empty(), "{pgn} {source}");
        }
        // A shaft seal has no Signal K path.
        let mut p = Payload::new(pgn);
        p.raw("source", 15).raw("instance", 0).set(field, 290.0);
        assert!(paths(&p).is_empty());
    }
}

#[test]
fn inside_humidity_carries_its_instance() {
    let mut p = Payload::new(130_313);
    p.raw("source", 0)
        .raw("instance", 1)
        .set("actualHumidity", 55.0);
    assert_number(&p, "environment.inside.1.relativeHumidity", 0.55);
}

#[test]
fn a_line_of_an_ac_input_and_output() {
    for (pgn, side) in [(127_503, "in"), (127_504, "out")] {
        let mut p = Payload::new(pgn);
        p.raw("instance", 2)
            .raw("numberOfLines", 1)
            .raw("line", 1)
            .set("voltage", 230.0)
            .set("current", 4.5)
            .set("frequency", 50.0)
            .set("realPower", 900.0)
            .set("reactivePower", 100.0)
            .set("powerFactor", 0.9);
        let base = format!("electrical.ac.{side}2.phase.B");
        for (name, value) in [
            ("voltage", 230.0),
            ("current", 4.5),
            ("frequency", 50.0),
            ("realPower", 900.0),
            ("reactivePower", 100.0),
            ("powerFactor", 0.9),
        ] {
            assert_number(&p, &format!("{base}.{name}"), value);
        }
        assert_eq!(paths(&p).len(), 6);
        p.raw("line", 3);
        assert!(paths(&p).is_empty(), "no line number, no entry");
        p.raw("line", 0).raw("instance", 4);
        assert!(paths(&p).is_empty(), "inputs and outputs 0 to 3");
    }
}

#[test]
fn the_states_of_a_charger_and_an_inverter_are_words() {
    let mut charger = Payload::new(127_507);
    charger.raw("instance", 1).raw("operatingState", 2);
    assert_eq!(
        word(&reports(&charger), "electrical.chargers.1.chargingMode"),
        "absorption"
    );
    let mut inverter = Payload::new(127_509);
    inverter.raw("instance", 0).raw("operatingState", 1);
    assert_eq!(
        word(&reports(&inverter), "electrical.inverters.0.inverterMode"),
        "ac passthrough"
    );
    charger.raw("operatingState", 15);
    inverter.raw("operatingState", 15);
    assert!(paths(&charger).is_empty());
    assert!(paths(&inverter).is_empty());
}

#[test]
fn a_switch_is_on_or_off_or_says_nothing() {
    let mut p = Payload::new(127_501);
    p.raw("instance", 7)
        .raw("indicator1", 1)
        .raw("indicator28", 0);
    let said = reports(&p);
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(close(
        number(&said, "electrical.switches.bank.7.1.state"),
        1.0
    ));
    assert!(close(
        number(&said, "electrical.switches.bank.7.28.state"),
        0.0
    ));
    p.raw("instance", 8);
    assert!(paths(&p).is_empty(), "banks 0 to 7");
}

#[test]
fn every_new_path_has_a_contract() {
    let mut all = Vec::new();
    for source in 0..=15 {
        let mut p = Payload::new(130_316);
        p.raw("source", source)
            .raw("instance", 0)
            .set("temperature", PI);
        all.extend(paths(&p));
    }
    for (pgn, fields) in [
        (127_503, ["line", "voltage", "current"]),
        (127_504, ["line", "voltage", "current"]),
    ] {
        let mut p = Payload::new(pgn);
        p.raw("instance", 0).raw(fields[0], 0).set(fields[1], 1.0);
        p.set(fields[2], 1.0)
            .set("powerFactor", -0.5)
            .set("reactivePower", -5.0);
        all.extend(paths(&p));
    }
    for path in all {
        assert!(contract::of(&path).is_some(), "{path}");
    }
}

// SPEC-0159 criterion 6: a numbered place that a transducer fills too still takes NMEA 2000 first.
#[test]
fn a_numbered_place_ranks_nmea2000_before_an_assigned_transducer() {
    for (source, path) in [
        (2, "environment.inside.0.temperature"),
        (14, "propulsion.engine0.exhaustTemperature"),
    ] {
        let assigned = Assignment::new('C', "t", path).unwrap();
        let config = store_config_with(&[Origin::new("can0")], &[assigned]);
        let mut p = Payload::new(130_316);
        p.raw("source", source)
            .raw("instance", 0)
            .set("temperature", 300.0);
        let mut store = Store::new(config);
        let key = Key::own(path).unwrap();
        store.apply(
            Monotonic::ZERO,
            &key,
            &SourceId::new("nmea0183:can0:IIXDR"),
            Report::good(Value::Number(1.0)),
        );
        for e in entries(&p.message(), &Origin::new("can0")) {
            store.apply(Monotonic::ZERO, &e.key, &e.source, e.report);
        }
        store.tick(Monotonic::ZERO);
        let read = store.cell().load().get(&key, Monotonic::ZERO).unwrap();
        assert!(read.source.as_str().starts_with("nmea2000:"), "{path}");
    }
}
