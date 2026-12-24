//! Tests for SPEC-0075, criteria 1 (the table), 2 to 6 and 9.

use engine_api::{Key, Value};
use navcore::store::Report;
use proptest::prelude::*;

use super::*;
use crate::nmea0183::checksum;
use crate::nmea0183::parse::parse;

const FRIDGE: &str = "environment.inside.refrigerator.temperature";

fn sentence(body: &str) -> Sentence {
    let line = format!("${body}*{:02X}", checksum(body));
    parse(&line).unwrap_or_else(|e| panic!("{line}: {e:?}"))
}

fn assign(kind: char, name: &str, path: &str) -> Assignment {
    Assignment::new(kind, name, path).unwrap_or_else(|| panic!("{kind} {name} {path}"))
}

fn values(body: &str, assigned: &[Assignment]) -> Vec<(String, String, f64)> {
    entries(&sentence(body), &Origin::new("eng"), assigned)
        .into_iter()
        .map(|entry| match entry.report {
            Report::Value {
                value: Value::Number(number),
                ..
            } => (
                entry.key.path.as_str().to_owned(),
                entry.source.as_str().to_owned(),
                (number * 100.0).round() / 100.0,
            ),
            other => panic!("{other:?}"),
        })
        .collect()
}

fn one(path: &str, value: f64) -> (String, String, f64) {
    (path.to_owned(), "nmea0183:eng:IIXDR".to_owned(), value)
}

#[test]
fn the_type_and_the_path_must_be_of_one_quantity() {
    let good = [
        ('C', "environment.outside.temperature", 60),
        ('C', "environment.water.temperature", 60),
        ('C', "environment.inside.temperature", 60),
        ('C', "environment.inside.engineRoom.temperature", 60),
        ('C', "propulsion.port.temperature", 60),
        ('C', "propulsion.port.oilTemperature", 60),
        ('C', "propulsion.port.coolantTemperature", 60),
        ('C', "propulsion.0.exhaustTemperature", 60),
        ('C', "propulsion.0.intakeManifoldTemperature", 60),
        ('C', "tanks.gas.1.temperature", 60),
        ('C', "electrical.batteries.house.temperature", 60),
        ('C', "electrical.alternators.1.regulatorTemperature", 60),
        ('P', "environment.outside.pressure", 60),
        ('P', "environment.inside.pressure", 60),
        ('P', "environment.inside.mainCabin.pressure", 60),
        ('P', "propulsion.port.oilPressure", 60),
        ('P', "propulsion.port.coolantPressure", 60),
        ('P', "propulsion.port.boostPressure", 60),
        ('P', "tanks.gas.1.pressure", 60),
        ('H', "environment.outside.relativeHumidity", 60),
        ('H', "environment.inside.relativeHumidity", 60),
        ('H', "environment.inside.mainCabin.relativeHumidity", 60),
        ('A', "navigation.attitude.roll", 2),
        ('A', "navigation.attitude.pitch", 2),
        ('A', "navigation.attitude.yaw", 2),
        ('A', "steering.rudderAngle", 2),
        ('T', "propulsion.port.revolutions", 5),
        ('U', "electrical.batteries.house.voltage", 10),
        ('U', "electrical.alternators.1.voltage", 10),
        ('U', "propulsion.port.alternatorVoltage", 10),
        ('I', "electrical.batteries.house.current", 10),
        ('I', "electrical.alternators.1.current", 10),
        ('V', "tanks.freshWater.1.currentVolume", 60),
        ('V', "tanks.fuel.port.currentVolume", 60),
        ('L', "environment.water.salinity", 60),
        ('F', "electrical.ac.shore.phase.single.frequency", 10),
        ('F', "electrical.ac.shore.phase.A.frequency", 10),
        ('F', "electrical.ac.gen.phase.B.frequency", 10),
        ('F', "electrical.ac.gen.phase.C.frequency", 10),
        ('F', "electrical.inverters.1.ac.frequency", 10),
        ('R', "propulsion.port.fuel.rate", 5),
        ('D', "environment.depth.belowTransducer", 5),
        ('D', "environment.depth.belowKeel", 5),
        ('D', "environment.depth.belowSurface", 5),
    ];
    for (kind, path, seconds) in good {
        assert_eq!(
            assign(kind, "x", path).timeout().as_secs(),
            seconds,
            "{path}"
        );
    }
    let long = "a".repeat(33);
    let bad = [
        ('C', "electrical.batteries.house.voltage".to_owned()),
        ('U', FRIDGE.to_owned()),
        ('C', "navigation.position".to_owned()),
        ('X', FRIDGE.to_owned()),
        ('C', "environment.inside..temperature".to_owned()),
        ('C', "environment.inside.a_b.temperature".to_owned()),
        ('C', format!("environment.inside.{long}.temperature")),
        ('V', "tanks.milk.1.currentVolume".to_owned()),
        ('C', String::new()),
        ('C', "propulsion.a_b.temperature".to_owned()),
        ('C', "propulsion.port.runTime".to_owned()),
        ('C', "tanks.milk.1.temperature".to_owned()),
        ('C', "tanks.gas.a_b.temperature".to_owned()),
        ('P', "tanks.milk.1.pressure".to_owned()),
        ('P', "tanks.gas.a_b.pressure".to_owned()),
        ('V', "tanks.fuel.a_b.currentVolume".to_owned()),
        ('F', "propulsion.port.revolutions".to_owned()),
        ('F', "electrical.ac.a_b.phase.A.frequency".to_owned()),
        ('F', "electrical.ac.shore.phase.D.frequency".to_owned()),
        ('R', "propulsion.a_b.fuel.rate".to_owned()),
        ('R', "propulsion.port.fuel.economyRate".to_owned()),
        ('D', "environment.depth.transducerToKeel".to_owned()),
        // Signal K has no path in newtons or for a humidity in kg/m3.
        ('N', "environment.outside.pressure".to_owned()),
        ('B', "environment.outside.airDensity".to_owned()),
    ];
    for (kind, path) in bad {
        assert_eq!(Assignment::new(kind, "x", &path), None, "{kind} {path}");
    }
}

#[test]
fn an_assignment_tells_what_it_was_made_of() {
    let assignment = assign('C', "TEMP2", FRIDGE);
    assert_eq!(
        (assignment.kind(), assignment.name(), assignment.path()),
        ('C', "TEMP2", FRIDGE)
    );
}

// The type of a group is one letter; a longer one is another type.
#[test]
fn a_type_of_two_letters_is_not_the_assigned_one() {
    let assigned = [assign('C', "TEMP2", FRIDGE)];
    let group = Transducer {
        kind: Some("CX".to_owned()),
        value: Some(4.0),
        unit: Some("C".to_owned()),
        name: Some("TEMP2".to_owned()),
    };
    assert!(!assigned[0].names(&group));
}

// Criterion 10: the added quantities arrive in SI.
#[test]
fn an_assigned_frequency_flow_and_length_are_in_si() {
    let assigned = [
        assign('F', "AC", "electrical.ac.shore.phase.single.frequency"),
        assign('R', "FUEL", "propulsion.port.fuel.rate"),
        assign('D', "SOUND", "environment.depth.belowTransducer"),
    ];
    let found: Vec<(String, f64)> = entries(
        &sentence("IIXDR,F,50.1,H,AC,R,0.002,I,FUEL,D,3.4,M,SOUND"),
        &Origin::new("eng"),
        &assigned,
    )
    .into_iter()
    .map(|entry| match entry.report {
        Report::Value {
            value: Value::Number(number),
            ..
        } => (entry.key.path.as_str().to_owned(), number),
        other => panic!("{other:?}"),
    })
    .collect();
    assert_eq!(found.len(), 3, "{found:?}");
    let value = |path: &str| {
        let found = found.iter().find(|(p, _)| p == path);
        found.unwrap_or_else(|| panic!("no {path}")).1
    };
    assert!((value("electrical.ac.shore.phase.single.frequency") - 50.1).abs() < 1e-9);
    // Litres a second to cubic metres a second.
    assert!((value("propulsion.port.fuel.rate") - 0.000_002).abs() < 1e-12);
    assert!((value("environment.depth.belowTransducer") - 3.4).abs() < 1e-9);
}

#[test]
fn an_assigned_group_fills_its_path_in_si() {
    let assigned = [assign('C', "TEMP2", FRIDGE)];
    assert_eq!(
        values("IIXDR,C,4.5,C,TEMP2", &assigned),
        [one(FRIDGE, 277.65)]
    );
    // Another name, another type.
    assert_eq!(values("IIXDR,C,4.5,C,TEMP3", &assigned), []);
    assert_eq!(values("IIXDR,U,4.5,V,TEMP2", &assigned), []);
}

#[test]
fn a_group_without_a_name_is_assigned_by_the_empty_name() {
    let assigned = [assign('U', "", "electrical.batteries.house.voltage")];
    assert_eq!(
        values("IIXDR,U,12.6,V,", &assigned),
        [one("electrical.batteries.house.voltage", 12.6)]
    );
}

#[test]
fn a_group_of_another_quantity_gives_nothing() {
    let assigned = [assign('C', "TEMP2", FRIDGE)];
    for body in [
        "IIXDR,C,4.5,P,TEMP2",
        "IIXDR,C,,C,TEMP2",
        "IIXDR,C,-300,C,TEMP2",
    ] {
        assert_eq!(values(body, &assigned), [], "{body}");
    }
    // The first good group of the name.
    assert_eq!(
        values("IIXDR,C,,C,TEMP2,C,5,C,TEMP2,C,6,C,TEMP2", &assigned),
        [one(FRIDGE, 278.15)]
    );
}

#[test]
fn an_assigned_group_is_only_what_the_user_says() {
    let assigned = [assign('C', "AirTemp", FRIDGE)];
    assert_eq!(
        values("IIXDR,C,4,C,AirTemp,A,-3,D,ROLL", &assigned),
        [one("navigation.attitude.roll", -0.05), one(FRIDGE, 277.15),]
    );
    assert_eq!(
        values("IIXDR,C,4,C,AirTemp", &[]),
        [one("environment.outside.temperature", 277.15)]
    );
}

// Criterion 5: the user says which transducer a path is.
#[test]
fn no_other_group_fills_an_assigned_path() {
    let assigned = [assign('C', "T", "environment.outside.temperature")];
    assert_eq!(
        values("IIXDR,C,4,C,AirTemp,C,8,C,T", &assigned),
        [one("environment.outside.temperature", 281.15)]
    );
    assert_eq!(values("IIXDR,C,4,C,AirTemp", &assigned), []);
}

#[test]
fn a_connection_without_assignments_is_as_before() {
    let body = sentence("IIXDR,C,4.5,C,TEMP2,C,20,C,AirTemp");
    let origin = Origin::new("other");
    assert_eq!(
        entries(&body, &origin, &[]),
        super::super::entries(&body, &origin)
    );
}

#[test]
fn a_key_of_an_assigned_path_is_the_own_vessel() {
    let assigned = [assign('C', "T", FRIDGE)];
    let got = entries(&sentence("IIXDR,C,1,C,T"), &Origin::new("eng"), &assigned);
    assert_eq!(got.first().map(|e| e.key.clone()), Key::own(FRIDGE).ok());
}

proptest! {
    #[test]
    fn any_transducers_never_panic(
        body in "IIXDR(,[ACPUX]?,-?[0-9]{0,4},[CPVX]?,(T|AirTemp)?){0,6}"
    ) {
        let assigned = [assign('C', "T", FRIDGE), assign('C', "AirTemp", "environment.water.temperature")];
        let line = format!("${body}*{:02X}", checksum(&body));
        if let Ok(sentence) = parse(&line) {
            entries(&sentence, &Origin::new("eng"), &assigned);
        }
    }
}
