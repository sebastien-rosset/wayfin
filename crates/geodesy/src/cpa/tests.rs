#![allow(clippy::unwrap_used)]

use proptest::prelude::*;

use super::*;

fn at(latitude: f64, longitude: f64) -> Position {
    Position::from_degrees(latitude, longitude).unwrap()
}

fn going(speed: f64, course: f64) -> Velocity {
    Velocity::new(speed, Angle::from_degrees(course))
}

fn close(value: f64, expected: f64) {
    assert!(
        (value - expected).abs() <= expected.abs() * 0.01 + 1.0,
        "{value} is not {expected}"
    );
}

// At 45 N a minute of latitude is 1111.3 m, and a minute of longitude 1111.3 * ... = 1314.0 m at
// 45 degrees for one hundredth of a degree (WGS84 tables: 111 132 m and 78 847 m a degree).
const NORTH: f64 = 111_132.0;
const EAST: f64 = 78_847.0;

// SPEC-0108, criterion 1.
#[test]
fn head_on_they_meet_in_the_middle() {
    let found = approach(
        at(45.0, 7.0),
        going(5.0, 0.0),
        at(45.02, 7.0),
        going(5.0, 180.0),
        0.0,
    )
    .unwrap();
    close(found.range, 0.02 * NORTH);
    close(found.distance, 0.0);
    close(found.time.unwrap(), 0.02 * NORTH / 10.0);
    close(found.relative_speed, 10.0);
}

#[test]
fn crossing_at_right_angles_they_pass_behind_and_ahead() {
    // Own goes north from 1000 m south of the crossing, the other west from 2000 m east of it,
    // both at 5 m/s. Relative position (2000, 1000), relative velocity (-5, -5): the least is at
    // 300 s and is (500, -500), 707 m.
    let found = approach(
        at(45.0, 7.0),
        going(5.0, 0.0),
        at(45.0 + 1000.0 / NORTH, 7.0 + 2000.0 / EAST),
        going(5.0, 270.0),
        0.0,
    )
    .unwrap();
    close(found.time.unwrap(), 300.0);
    close(found.distance, 707.1);
}

#[test]
fn overtaking_and_parallel() {
    // 1 km ahead on the same course, 2 m/s slower: reached in 500 s.
    let ahead = at(45.0 + 1000.0 / NORTH, 7.0);
    let found = approach(at(45.0, 7.0), going(6.0, 0.0), ahead, going(4.0, 0.0), 0.0).unwrap();
    close(found.time.unwrap(), 500.0);
    close(found.distance, 0.0);
    // Abeam on the same course and speed: no time, and the distance stays.
    let abeam = at(45.0, 7.0 + 500.0 / EAST);
    let found = approach(at(45.0, 7.0), going(5.0, 0.0), abeam, going(5.0, 0.0), 0.0).unwrap();
    assert_eq!(found.time, None);
    close(found.distance, 500.0);
}

#[test]
fn one_that_moves_away_has_passed() {
    let found = approach(
        at(45.0, 7.0),
        going(0.0, 0.0),
        at(45.01, 7.0),
        going(5.0, 0.0),
        0.0,
    )
    .unwrap();
    assert!(found.time.unwrap() < 0.0);
}

#[test]
fn across_the_date_line_is_near() {
    let found = approach(
        at(0.0, 179.999),
        going(0.0, 0.0),
        at(0.0, -179.999),
        going(0.0, 0.0),
        0.0,
    )
    .unwrap();
    close(found.range, 222.6);
}

#[test]
fn a_speed_that_is_no_number_gives_nothing() {
    let bad = Velocity {
        east: f64::NAN,
        north: 0.0,
    };
    let here = at(0.0, 0.0);
    assert_eq!(approach(here, bad, here, Velocity::default(), 0.0), None);
}

// SPEC-0108, criterion 11.
proptest! {
    #[test]
    fn nothing_gives_a_nan(
        a in (-90.0..=90.0, -180.0..=180.0),
        b in (-90.0..=90.0, -180.0..=180.0),
        u in (any::<f64>(), any::<f64>()),
        v in (any::<f64>(), any::<f64>()),
    ) {
        let velocity = |(east, north)| Velocity { east, north };
        if let Some(found) = approach(at(a.0, a.1), velocity(u), at(b.0, b.1), velocity(v), 0.0) {
            prop_assert!(found.range.is_finite() && found.distance.is_finite());
            prop_assert!(found.relative_speed.is_finite());
            prop_assert!(found.time.is_none_or(f64::is_finite));
        }
    }
}

#[test]
fn an_old_position_is_carried_on() {
    let found = approach(
        at(45.0, 7.0),
        going(0.0, 0.0),
        at(45.02, 7.0),
        going(5.0, 180.0),
        60.0,
    )
    .unwrap();
    close(found.range, 0.02 * NORTH - 300.0);
}
