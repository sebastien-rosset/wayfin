//! SPEC-0370, criteria 1 to 8. One minute of latitude is one nautical mile, 1,852 m.

use engine_api::{Position, Quality, Value};

use super::*;

fn position() -> Key {
    key("navigation.position")
}

/// A fix `metres` north of 47° N 122° W.
fn fix(metres: f64) -> Report {
    let latitude = 47.0 + metres / 1852.0 / 60.0;
    Report::good(Value::Position(
        Position::from_degrees(latitude, -122.0).expect("a position"),
    ))
}

fn checking() -> Store {
    Store::new(Config::new().with_plausibility())
}

fn quality(store: &mut Store, at: u64, key: &Key, report: Report) -> Quality {
    store.apply(secs(at), key, &source("gps"), report);
    store.tick(secs(at));
    snapshot(store).get(key, secs(at)).expect("a value").quality
}

// Criteria 1 and 2: 100 m and one second at 51.444 m/s is 151 m.
#[test]
fn a_jump_is_kept_and_marked() {
    let mut store = checking();
    assert_eq!(quality(&mut store, 1, &position(), fix(0.0)), Quality::Good);
    assert_eq!(
        quality(&mut store, 2, &position(), fix(145.0)),
        Quality::Good
    );
    let far = quality(&mut store, 3, &position(), fix(145.0 + 160.0));
    assert_eq!(far, Quality::Suspect);
    let reading = snapshot(&store).get(&position(), secs(3)).expect("kept");
    assert_eq!(Report::good(reading.value), fix(305.0));
}

// Criterion 3.
#[test]
fn a_position_that_comes_back_is_good_at_once() {
    let mut store = checking();
    quality(&mut store, 1, &position(), fix(0.0));
    quality(&mut store, 2, &position(), fix(5000.0));
    assert_eq!(quality(&mut store, 3, &position(), fix(6.0)), Quality::Good);
}

// Criterion 4.
#[test]
fn the_fifth_consistent_position_is_the_new_truth() {
    let mut store = checking();
    quality(&mut store, 1, &position(), fix(0.0));
    for (at, n) in (2..6).zip(0_u32..) {
        let report = fix(5000.0 + f64::from(n));
        assert_eq!(
            quality(&mut store, at, &position(), report),
            Quality::Suspect
        );
    }
    assert_eq!(
        quality(&mut store, 6, &position(), fix(5004.0)),
        Quality::Good
    );
    assert_eq!(
        quality(&mut store, 7, &position(), fix(5005.0)),
        Quality::Good
    );
}

// Criterion 4: positions that jump about never become the truth.
#[test]
fn scattered_jumps_stay_suspect() {
    let mut store = checking();
    quality(&mut store, 1, &position(), fix(0.0));
    for at in 2..12 {
        let far = if at % 2 == 0 { 5000.0 } else { -5000.0 };
        assert_eq!(
            quality(&mut store, at, &position(), fix(far)),
            Quality::Suspect
        );
    }
}

// Criterion 5.
#[test]
fn an_impossible_speed_is_suspect_every_time() {
    let mut store = checking();
    for at in 1..8 {
        assert_eq!(
            quality(&mut store, at, &sog(), number(60.0)),
            Quality::Suspect
        );
    }
    assert_eq!(quality(&mut store, 8, &sog(), number(51.4)), Quality::Good);
}

// Criterion 6: ten seconds allow 614 m.
#[test]
fn silence_allows_only_what_the_time_allows() {
    let mut store = checking();
    quality(&mut store, 1, &position(), fix(0.0));
    store.apply(secs(2), &position(), &source("gps"), Report::NoValidData);
    assert_eq!(
        quality(&mut store, 11, &position(), fix(700.0)),
        Quality::Suspect
    );
    assert_eq!(
        quality(&mut store, 12, &position(), fix(600.0)),
        Quality::Good
    );
}

// Criterion 7.
#[test]
fn a_store_that_does_not_check_marks_nothing() {
    let mut store = Store::new(Config::new());
    quality(&mut store, 1, &position(), fix(0.0));
    assert_eq!(
        quality(&mut store, 2, &position(), fix(5000.0)),
        Quality::Good
    );
    assert_eq!(quality(&mut store, 3, &sog(), number(900.0)), Quality::Good);
}

// Criterion 8.
#[test]
fn a_value_its_source_doubts_moves_no_reference() {
    let mut store = checking();
    quality(&mut store, 1, &position(), fix(0.0));
    let doubted = match fix(5000.0) {
        Report::Value { value, .. } => Report::Value {
            value,
            quality: Quality::Suspect,
        },
        Report::NoValidData => unreachable!(),
    };
    assert_eq!(
        quality(&mut store, 2, &position(), doubted),
        Quality::Suspect
    );
    assert_eq!(quality(&mut store, 3, &position(), fix(3.0)), Quality::Good);
}
