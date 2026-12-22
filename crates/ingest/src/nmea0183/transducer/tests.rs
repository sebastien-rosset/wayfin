//! Tests of SPEC-0033.

use std::f64::consts::PI;

use proptest::prelude::*;

use super::*;

fn group(kind: &str, value: Option<f64>, unit: &str, name: &str) -> Transducer {
    let text = |t: &str| (!t.is_empty()).then(|| t.to_string());
    Transducer {
        kind: text(kind),
        value,
        unit: text(unit),
        name: text(name),
    }
}

fn si(kind: &str, value: f64, unit: &str) -> Option<f64> {
    measure(&group(kind, Some(value), unit, "")).map(|m| m.value)
}

fn close(found: Option<f64>, expected: f64) {
    let value = found.expect("a measurement");
    assert!(
        (value - expected).abs() <= 1e-9 * expected.abs().max(1.0),
        "{value} is not {expected}"
    );
}

// Criterion 1.
#[test]
fn the_table_is_well_formed() {
    assert_eq!(ROWS.len(), 17);
    for (i, row) in ROWS.iter().enumerate() {
        assert!(row.scale > 0.0, "{row:?}");
        assert!(
            row.kind.is_ascii_uppercase() && row.unit.is_ascii_uppercase(),
            "{row:?}"
        );
        for other in &ROWS[i + 1..] {
            assert!(
                !(row.kind == other.kind && row.unit == other.unit),
                "{row:?} twice"
            );
        }
    }
}

// Criterion 2.
#[test]
fn every_row_converts_to_si() {
    close(si("C", 20.0, "C"), 293.15);
    close(si("C", 68.0, "F"), 293.15);
    close(si("C", 293.15, "K"), 293.15);
    close(si("A", 180.0, "D"), PI);
    close(si("P", 1.01325, "B"), 101_325.0);
    close(si("P", 101_325.0, "P"), 101_325.0);
    close(si("H", 50.0, "P"), 0.5);
    // The quantity of each row.
    let quantity = |k: &str, u: &str| measure(&group(k, Some(1.0), u, "")).map(|m| m.quantity);
    assert_eq!(quantity("C", "C"), Some(Quantity::Temperature));
    assert_eq!(quantity("C", "F"), Some(Quantity::Temperature));
    assert_eq!(quantity("C", "K"), Some(Quantity::Temperature));
    assert_eq!(quantity("A", "D"), Some(Quantity::Angle));
    assert_eq!(quantity("P", "B"), Some(Quantity::Pressure));
    assert_eq!(quantity("P", "P"), Some(Quantity::Pressure));
    assert_eq!(quantity("H", "P"), Some(Quantity::RelativeHumidity));
    for (kind, unit, value, expected, what) in [
        ("F", "H", 50.0, 50.0, Quantity::Frequency),
        ("N", "N", 5.0, 5.0, Quantity::Force),
        ("R", "I", 2.0, 0.002, Quantity::FlowRate),
        ("T", "R", 1800.0, 30.0, Quantity::Rotation),
        ("V", "M", 3.0, 3.0, Quantity::Volume),
        ("D", "M", 4.0, 4.0, Quantity::Length),
        ("U", "V", 12.5, 12.5, Quantity::Voltage),
        ("I", "A", 2.0, 2.0, Quantity::Current),
        ("B", "K", 0.01, 0.01, Quantity::AbsoluteHumidity),
        ("L", "S", 35.0, 0.035, Quantity::Salinity),
    ] {
        close(si(kind, value, unit), expected);
        assert_eq!(quantity(kind, unit), Some(what), "{kind} {unit}");
    }
    // The same unit letter means different things with different types.
    close(si("P", 100.0, "P"), 100.0);
    close(si("H", 100.0, "P"), 1.0);
    // Zero and negative values scale like any other.
    close(si("C", 0.0, "C"), 273.15);
    close(si("C", -40.0, "F"), 233.15);
    close(si("A", -37.0, "D"), -37.0 * PI / 180.0);
}

// Criterion 3.
#[test]
fn the_public_examples() {
    let pitch = measure(&group("A", Some(171.0), "D", "PITCH")).expect("pitch");
    close(Some(pitch.value), 171.0 * PI / 180.0);
    assert_eq!(pitch.role, Some(Role::Pitch));
    let roll = measure(&group("A", Some(-37.0), "D", "ROLL")).expect("roll");
    close(Some(roll.value), -37.0 * PI / 180.0);
    assert_eq!(roll.role, Some(Role::Roll));
    let baro = measure(&group("P", Some(1.01408), "B", "Barometer")).expect("barometer");
    close(Some(baro.value), 101_408.0);
    assert_eq!(baro.quantity, Quantity::Pressure);
    assert_eq!(baro.role, Some(Role::BarometricPressure));
    let air = measure(&group("C", Some(19.8), "C", "AirTemp")).expect("air");
    close(Some(air.value), 292.95);
    assert_eq!(air.role, Some(Role::AirTemperature));
    assert_eq!(measure(&group("G", Some(367.0), "", "MAGX")), None);
    assert_eq!(measure(&group("G", Some(-8984.0), "", "MAGZ")), None);
}

// Criterion 4.
#[test]
fn a_group_that_is_not_in_the_table_is_not_a_measurement() {
    for (kind, unit) in [
        ("G", "D"),
        ("S", ""),
        ("Z", "s"),
        ("D", "B"),
        ("F", "R"),
        ("V", "P"),
        ("C", "S"),
        ("C", "D"),
        ("A", "C"),
        ("P", "H"),
        ("H", "C"),
        ("c", "C"),
        ("C", "c"),
        ("CC", "C"),
        ("C", "CC"),
        ("C", ""),
        ("", "C"),
        ("", ""),
    ] {
        assert_eq!(
            measure(&group(kind, Some(1.0), unit, "NAME")),
            None,
            "{kind:?} {unit:?}"
        );
    }
    assert_eq!(measure(&group("C", None, "C", "")), None);
    assert_eq!(measure(&group("C", Some(f64::NAN), "C", "")), None);
    assert_eq!(measure(&group("A", Some(f64::INFINITY), "D", "")), None);
}

// Criterion 5.
#[test]
fn a_value_no_sensor_can_have_is_dropped() {
    assert_eq!(si("C", -300.0, "C"), None);
    assert_eq!(si("C", -273.16, "C"), None);
    assert_eq!(si("C", -460.0, "F"), None);
    assert_eq!(si("C", -1.0, "K"), None);
    assert_eq!(si("H", -0.1, "P"), None);
    assert_eq!(si("H", 100.1, "P"), None);
    assert_eq!(si("H", -99.0, "P"), None);
    close(si("C", 0.0, "K"), 0.0);
    close(si("H", 0.0, "P"), 0.0);
    close(si("H", 100.0, "P"), 1.0);
    close(si("C", -273.15, "C"), 0.0);
    // A rounding error just outside a limit is pulled back to it.
    assert_eq!(si("C", -273.150_000_000_001, "C"), Some(0.0));
    assert_eq!(si("H", 100.000_000_000_1, "P"), Some(1.0));
    assert_eq!(si("C", -273.15 - 1e-6, "C"), None);
    // No check on angles or pressure.
    close(si("A", -720.0, "D"), -4.0 * PI);
    close(si("P", -1.0, "B"), -100_000.0);
}

// Criterion 6.
#[test]
fn a_name_gives_its_role_on_its_type_only() {
    let role = |kind: &str, name: &str| {
        let unit = match kind {
            "A" => "D",
            "P" => "B",
            _ => "C",
        };
        measure(&group(kind, Some(1.0), unit, name)).and_then(|m| m.role)
    };
    let table = [
        ("A", "ROLL", Role::Roll),
        ("A", "PTCH", Role::Pitch),
        ("A", "PITCH", Role::Pitch),
        ("C", "AirTemp", Role::AirTemperature),
        ("C", "TempAir", Role::AirTemperature),
        ("C", "ENV_OUTAIR_T", Role::AirTemperature),
        ("C", "ENV_OUTSIDE_T", Role::AirTemperature),
        ("C", "WTHI", Role::WaterTemperature),
        ("C", "ENV_WATER_T", Role::WaterTemperature),
        ("P", "Barometer", Role::BarometricPressure),
        ("P", "BARO", Role::BarometricPressure),
        ("P", "ENV_ATMOS_P", Role::BarometricPressure),
    ];
    for (kind, name, expected) in table {
        assert_eq!(role(kind, name), Some(expected), "{kind} {name}");
        for other in ["A", "C", "P"].into_iter().filter(|&o| o != kind) {
            assert_eq!(role(other, name), None, "{other} {name}");
        }
    }
    for name in ["roll", "Roll", "ROLL ", " ROLL", "ROLLS", "YAW", "HEEL", ""] {
        assert_eq!(role("A", name), None, "{name:?}");
    }
    // The group has no name at all.
    let nameless = Transducer {
        kind: Some("A".into()),
        value: Some(1.0),
        unit: Some("D".into()),
        name: None,
    };
    assert_eq!(measure(&nameless).map(|m| m.role), Some(None));
}

proptest! {
    // Criterion 7.
    #[test]
    fn measurement_never_panics(
        kind in proptest::option::of(".{0,3}"),
        value in proptest::option::of(proptest::num::f64::ANY),
        unit in proptest::option::of(".{0,3}"),
        name in proptest::option::of(".{0,8}"),
    ) {
        let g = Transducer { kind, value, unit, name };
        let before = format!("{g:?}");
        let _ = measure(&g);
        prop_assert_eq!(format!("{g:?}"), before);
    }
}
