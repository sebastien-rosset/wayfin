//! SPEC-0138, criterion 5: what a path takes.

use std::borrow::Cow;
use std::f64::consts::{PI, TAU};

use engine_api::Value;
use geodesy::Position;

use super::*;

fn takes(path: &str, value: f64) -> bool {
    of(path).is_some_and(|contract| contract.admits(&Value::Number(value)))
}

#[test]
fn a_number_is_taken_within_the_range_of_its_path_and_not_outside_it() {
    for (path, low, high) in [
        ("navigation.headingTrue", 0.0, TAU),
        ("environment.wind.angleApparent", -PI, PI),
        ("navigation.attitude.roll", -TAU, TAU),
        ("tanks.fuel.0.currentLevel", 0.0, 1.0),
        ("propulsion.engine0.engineTorque", -1.0, 1.0),
    ] {
        assert!(takes(path, low) && takes(path, high), "{path}");
        assert!(!takes(path, low - 0.001), "{path} below");
        assert!(!takes(path, high + 0.001), "{path} above");
    }
}

#[test]
fn a_path_that_cannot_be_negative_takes_zero_and_one_without_limits_takes_both_signs() {
    for path in [
        "navigation.speedOverGround",
        "environment.depth.belowTransducer",
        "environment.water.temperature",
    ] {
        assert!(takes(path, 0.0) && takes(path, 1e9), "{path}");
        assert!(!takes(path, -0.001), "{path}");
    }
    for path in [
        "environment.depth.belowKeel",
        "navigation.speedThroughWater",
        "electrical.batteries.3.current",
    ] {
        assert!(takes(path, -5.0) && takes(path, 5.0), "{path}");
    }
}

#[test]
fn a_number_that_is_not_finite_is_never_taken() {
    for (pattern, _) in PATHS {
        let path = pattern.replace('*', "x");
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(!takes(&path, bad), "{path} {bad}");
        }
    }
}

#[test]
fn a_value_of_another_type_is_not_taken() {
    let word = |text: &'static str| Value::Code(Cow::Borrowed(text));
    let position = Position::from_degrees(1.0, 2.0).map(Value::Position);
    let method = of("navigation.gnss.methodQuality");
    assert!(method.is_some_and(|c| c.admits(&word("GNSS Fix"))));
    assert!(method.is_some_and(|c| !c.admits(&word("Forward"))));
    assert!(method.is_some_and(|c| !c.admits(&Value::Number(1.0))));
    let here = of("navigation.position");
    assert!(position.is_ok_and(|p| here.is_some_and(|c| c.admits(&p))));
    assert!(here.is_some_and(|c| !c.admits(&Value::Number(1.0))));
    let when = of("navigation.datetime");
    assert!(when.is_some_and(|c| c.admits(&Value::Time(0))));
}

#[test]
fn a_path_without_a_contract_has_none() {
    for path in [
        "navigation.speedOverGroundd",
        "navigation",
        "navigation.position.latitude",
        "propulsion.revolutions",
        "tanks.fuel.currentLevel",
        "environment.inside.a.b.temperature",
    ] {
        assert_eq!(of(path), None, "{path}");
    }
}
