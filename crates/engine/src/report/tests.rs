//! Tests for SPEC-0051, criterion 12: the values as text.

use std::time::Duration;

use geodesy::Position;
use ingest::mapping::ROWS;
use navcore::store::{
    Config, Key, Monotonic, PathConfig, Quality, Report, SourceId, SourcePattern, Store, Value,
};

use super::*;

fn ms(millis: u64) -> Monotonic {
    Monotonic::from_millis(millis)
}

fn number(store: &mut Store, path: &str, source: &str, at: u64) {
    let value = Report::Value {
        value: Value::Number(1.5),
        quality: Quality::Good,
    };
    let key = Key::own(path).expect("path");
    let source = SourceId::new(source);
    store.apply(ms(at), &key, &source, value);
}

fn text(store: &Store, now: u64) -> String {
    let mut out = Vec::new();
    write_values(&mut out, &store.cell().load(), ms(now)).expect("a vector takes it");
    String::from_utf8(out).expect("text")
}

#[test]
fn every_path_of_the_mapping_is_printed_with_its_unit() {
    let units = [
        ("environment.depth.belowKeel", "m"),
        ("environment.depth.belowSurface", "m"),
        ("environment.depth.belowTransducer", "m"),
        ("environment.outside.dewPointTemperature", "K"),
        ("environment.outside.pressure", "Pa"),
        ("environment.outside.relativeHumidity", ""),
        ("environment.outside.temperature", "K"),
        ("environment.water.temperature", "K"),
        ("environment.wind.angleApparent", "rad"),
        ("environment.wind.angleTrueWater", "rad"),
        ("environment.wind.directionMagnetic", "rad"),
        ("environment.wind.directionTrue", "rad"),
        ("environment.wind.speedApparent", "m/s"),
        ("environment.wind.speedTrue", "m/s"),
        ("navigation.courseOverGroundMagnetic", "rad"),
        ("navigation.courseOverGroundTrue", "rad"),
        ("navigation.gnss.antennaAltitude", "m"),
        ("navigation.gnss.differentialAge", "s"),
        ("navigation.gnss.differentialReference", ""),
        ("navigation.gnss.geoidalSeparation", "m"),
        ("navigation.gnss.horizontalDilution", ""),
        ("navigation.gnss.positionDilution", ""),
        ("navigation.gnss.satellites", ""),
        ("navigation.headingMagnetic", "rad"),
        ("navigation.headingTrue", "rad"),
        ("navigation.log", "m"),
        ("navigation.magneticDeviation", "rad"),
        ("navigation.magneticVariation", "rad"),
        ("navigation.rateOfTurn", "rad/s"),
        ("navigation.speedOverGround", "m/s"),
        ("navigation.speedThroughWater", "m/s"),
        ("navigation.trip.log", "m"),
        ("steering.rudderAngle", "rad"),
    ];
    // Positions and codes (SPEC-0053) are not numbers; their own tests print them.
    let not_numbers = [
        "navigation.position",
        "navigation.gnss.methodQuality",
        "navigation.gnss.integrity",
    ];
    for row in ROWS {
        assert!(
            not_numbers.contains(&row.path) || units.iter().any(|(p, _)| *p == row.path),
            "no unit is expected for {}",
            row.path
        );
    }
    for (path, unit) in units {
        let mut store = Store::new(Config::new());
        number(&mut store, path, "a", 0);
        store.tick(ms(100));
        assert_eq!(
            text(&store, 100),
            format!("{path} 1.5000 {unit} from a age 0.1 s\n")
        );
    }
}

// SPEC-0053, criterion 8.
#[test]
fn a_code_is_printed_as_it_is_with_no_unit() {
    for (path, word) in [
        ("navigation.gnss.methodQuality", "Estimated (DR) mode"),
        ("navigation.gnss.integrity", "no Integrity checking"),
    ] {
        let mut store = Store::new(Config::new());
        let value = Report::good(Value::Code(word));
        let key = Key::own(path).expect("path");
        store.apply(ms(0), &key, &SourceId::new("a"), value);
        store.tick(ms(100));
        assert_eq!(
            text(&store, 100),
            format!("{path} {word} from a age 0.1 s\n")
        );
    }
}

#[test]
fn a_position_is_in_degrees() {
    let mut store = Store::new(Config::new());
    let value = Report::Value {
        value: Value::Position(Position::from_degrees(48.5, -11.25).expect("position")),
        quality: Quality::Good,
    };
    let key = Key::own("navigation.position").expect("path");
    let source = SourceId::new("a");
    store.apply(ms(0), &key, &source, value);
    store.tick(ms(0));
    assert_eq!(
        text(&store, 0),
        "navigation.position 48.500000 -11.250000 deg from a age 0.0 s\n"
    );
}

// SPEC-0063, criterion 12.
#[test]
fn fresh_but_unselected_is_not_used() {
    let path = "navigation.speedOverGround";
    let settings = PathConfig::new(Duration::from_secs(5))
        .expect("a timeout")
        .with_pattern_priority(vec![SourcePattern::Between {
            prefix: "listed".into(),
            suffix: "".into(),
        }]);
    let config = Config::new().with_path(Key::own(path).expect("path"), settings);
    let mut store = Store::new(config);
    number(&mut store, path, "other", 0);
    store.tick(ms(0));
    assert_eq!(
        text(&store, 0),
        format!("{path} 1.5000 m/s from other age 0.0 s not used\n")
    );
    // Once it is old, that is what matters.
    assert_eq!(
        text(&store, 6000),
        format!("{path} 1.5000 m/s from other age 6.0 s stale\n")
    );
}

#[test]
fn a_selected_value_read_after_its_timeout_is_stale() {
    let mut store = Store::new(Config::new());
    number(&mut store, "navigation.log", "a", 0);
    store.tick(ms(0));
    assert!(text(&store, 6000).ends_with("age 6.0 s stale\n"));
}
