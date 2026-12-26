//! SPEC-0138, criterion 7: every path that a mapping or the engine can fill has a contract.

use std::collections::BTreeSet;

use engine_api::Monotonic;
use ingest::mapping::assigned::Assignment;
use ingest::mapping::n2k::Mapper;
use ingest::mapping::{Origin, ROWS, n2k};
use ingest::n2k::Message;
use ingest::n2k::pgn::definitions;
use navcore::contract;

#[path = "n2k_payloads/mod.rs"]
#[expect(dead_code, reason = "only its payload generator is used here")]
mod n2k_payloads;
use n2k_payloads::{Random, payloads};

fn without_contract<'a>(paths: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
    paths
        .into_iter()
        .filter(|path| contract::of(path).is_none())
        .collect()
}

#[test]
fn every_path_of_the_two_tables_has_a_contract() {
    let paths = ROWS
        .iter()
        .map(|row| row.path)
        .chain(n2k::ROWS.iter().map(|row| row.path));
    assert_eq!(without_contract(paths), Vec::<&str>::new());
}

/// The paths of engines, tanks and batteries carry an instance and are in no table.
#[test]
fn every_path_of_an_engine_a_tank_or_a_battery_has_a_contract() {
    let mut random = Random(1);
    let mut mapper = Mapper::new(Origin::new("bus"));
    let mut paths = BTreeSet::new();
    for pgn in [127_488, 127_489, 127_493, 127_505, 127_506, 127_508] {
        for definition in definitions(pgn) {
            payloads(Some(definition), &mut random, |data| {
                let message = Message {
                    priority: 3,
                    pgn,
                    source: 8,
                    destination: None,
                    time: None,
                    data: data.to_vec(),
                };
                for entry in mapper.entries(&message, Monotonic::ZERO) {
                    paths.insert(entry.key.path.as_str().to_owned());
                }
            });
        }
    }
    assert!(paths.len() > 100, "{}", paths.len());
    assert_eq!(
        without_contract(paths.iter().map(String::as_str)),
        Vec::<&str>::new()
    );
}

/// One path for every form that a transducer can be assigned to (SPEC-0075).
#[test]
fn every_path_a_transducer_can_fill_has_a_contract() {
    let forms = [
        ('C', "environment.outside.temperature"),
        ('C', "environment.water.temperature"),
        ('C', "environment.inside.temperature"),
        ('C', "environment.inside.saloon.temperature"),
        ('C', "propulsion.port.coolantTemperature"),
        ('C', "propulsion.port.exhaustTemperature"),
        ('C', "propulsion.port.intakeManifoldTemperature"),
        ('C', "tanks.fuel.1.temperature"),
        ('C', "electrical.batteries.1.temperature"),
        ('C', "electrical.alternators.1.regulatorTemperature"),
        ('P', "environment.outside.pressure"),
        ('P', "environment.inside.saloon.pressure"),
        ('P', "propulsion.port.boostPressure"),
        ('P', "tanks.fuel.1.pressure"),
        ('H', "environment.inside.saloon.relativeHumidity"),
        ('A', "navigation.attitude.roll"),
        ('A', "steering.rudderAngle"),
        ('T', "propulsion.port.revolutions"),
        ('U', "electrical.alternators.1.voltage"),
        ('U', "propulsion.port.alternatorVoltage"),
        ('I', "electrical.alternators.1.current"),
        ('V', "tanks.freshWater.1.currentVolume"),
        ('L', "environment.water.salinity"),
        ('F', "electrical.ac.shore.phase.A.frequency"),
        ('F', "electrical.inverters.1.ac.frequency"),
        ('R', "propulsion.port.fuel.rate"),
        ('D', "environment.depth.belowKeel"),
    ];
    for (kind, path) in forms {
        assert!(Assignment::new(kind, "T", path).is_some(), "{kind} {path}");
        assert!(contract::of(path).is_some(), "{path}");
    }
}
