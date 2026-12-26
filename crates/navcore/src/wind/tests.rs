//! Tests for SPEC-0098. Expected values are written out, not computed with the code under test.

use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::time::Duration;

use proptest::prelude::*;

use super::*;
use crate::store::Config;
use crate::store::PathConfig;
use crate::store::Report;
use engine_api::{Freshness, Key, Quality, Reading, SourceId, StatementOrigin, Value};

const ANGLE: &str = "environment.wind.angleApparent";
const SPEED: &str = "environment.wind.speedApparent";
const STW: &str = "navigation.speedThroughWater";
const SOG: &str = "navigation.speedOverGround";
const COG: &str = "navigation.courseOverGroundTrue";
const HEADING: &str = "navigation.headingTrue";
const MAGNETIC: &str = "navigation.headingMagnetic";
const VARIATION: &str = "navigation.magneticVariation";
const WATER_ANGLE: &str = "environment.wind.angleTrueWater";
const WATER_SPEED: &str = "environment.wind.speedTrue";
const DIRECTION: &str = "environment.wind.directionTrue";
const GROUND_SPEED: &str = "environment.wind.speedOverGround";
const GROUND_ANGLE: &str = "environment.wind.angleTrueGround";

fn near(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "{actual} is not {expected}"
    );
}

fn deg(degrees: f64) -> f64 {
    degrees.to_radians()
}

#[test]
fn over_the_water_from_dead_ahead_and_abeam() {
    let none = over_water(0.0, 5.0, 5.0).expect("a wind");
    near(none.speed, 0.0);
    let beam = over_water(FRAC_PI_2, 5.0, 5.0).expect("a wind");
    near(beam.speed, 50.0_f64.sqrt());
    near(beam.angle, deg(135.0));
    let port = over_water(-FRAC_PI_2, 5.0, 5.0).expect("a wind");
    near(port.angle, deg(-135.0));
}

#[test]
fn a_current_makes_the_two_winds_differ() {
    let water = over_water(deg(45.0), 8.0, 5.0).expect("a wind");
    near(water.speed, 5.694_862_378_062_897);
    near(water.angle, 1.455_197_489_874_368_7);
    let ground = over_ground(deg(45.0), 8.0, 0.0, Some(deg(30.0)), 6.0).expect("a wind");
    near(ground.speed, 2.696_501_562_441_498_7);
    near(ground.direction, 1.399_102_331_227_460_4);
    near(ground.angle, 1.399_102_331_227_460_4);
}

#[test]
fn over_the_ground_the_angle_is_off_the_heading() {
    let ground = over_ground(deg(45.0), 8.0, deg(100.0), Some(deg(30.0)), 6.0).expect("a wind");
    near(ground.speed, 11.856_279_059_093_84);
    near(ground.direction, 3.007_199_417_080_739);
    near(ground.angle, 1.261_870_165_086_409_5);
}

#[test]
fn without_a_course_only_a_boat_that_hardly_moves_has_a_ground_wind() {
    let still = over_ground(0.0, 4.0, deg(90.0), None, 0.2).expect("a wind");
    near(still.speed, 4.0);
    near(still.direction, FRAC_PI_2);
    near(still.angle, 0.0);
    assert_eq!(over_ground(0.0, 4.0, 0.0, None, 0.25), None);
}

proptest! {
    #[test]
    fn finite_inputs_give_finite_results_in_range(
        a in proptest::num::f64::NORMAL | proptest::num::f64::ZERO,
        s in proptest::num::f64::NORMAL | proptest::num::f64::ZERO,
        h in proptest::num::f64::NORMAL | proptest::num::f64::ZERO,
        c in proptest::option::of(proptest::num::f64::NORMAL | proptest::num::f64::ZERO),
        g in proptest::num::f64::NORMAL | proptest::num::f64::ZERO,
    ) {
        if let Some(wind) = over_water(a, s, g) {
            prop_assert!(wind.speed.is_finite() && wind.speed >= 0.0);
            prop_assert!(wind.angle > -PI - 1e-12 && wind.angle <= PI);
        }
        if let Some(wind) = over_ground(a, s, h, c, g) {
            prop_assert!(wind.speed.is_finite() && wind.speed >= 0.0);
            prop_assert!((0.0..TAU).contains(&wind.direction));
            prop_assert!(wind.angle > -PI - 1e-12 && wind.angle <= PI);
        }
    }
}

// --- With the store --------------------------------------------------------------------------------

fn ms(millis: u64) -> Monotonic {
    Monotonic::from_millis(millis)
}

fn key(path: &str) -> Key {
    Key::own(path).expect("a path")
}

/// A boat: a store whose wind paths rank `instrument` before the computed source.
struct Boat {
    store: Store,
    wind: TrueWind,
}

impl Boat {
    fn new() -> Self {
        let mut config = Config::new()
            .with_default_timeout(Duration::from_secs(2))
            .expect("a timeout");
        for (path, derived) in [
            (WATER_ANGLE, WATER_SOURCE),
            (WATER_SPEED, WATER_SOURCE),
            (DIRECTION, GROUND_SOURCE),
            (GROUND_SPEED, GROUND_SOURCE),
        ] {
            let settings = PathConfig::new(Duration::from_secs(2))
                .expect("a timeout")
                .with_priority(vec![SourceId::new("instrument"), SourceId::new(derived)]);
            config = config.with_path(key(path), settings);
        }
        Self {
            store: Store::new(config),
            wind: TrueWind::default(),
        }
    }

    fn says(&mut self, at: u64, path: &str, value: f64) {
        self.from(at, path, "sensor", Report::good(Value::Number(value)));
    }

    fn from(&mut self, at: u64, path: &str, source: &str, report: Report) {
        self.store
            .apply(ms(at), &key(path), &SourceId::new(source), report);
    }

    /// What the engine does at a tick. Two, so that inputs are selected before they are used.
    fn run(&mut self, now: u64) {
        self.store.tick(ms(now));
        self.wind.update(&mut self.store, ms(now));
        self.store.tick(ms(now + 50));
    }

    fn get(&self, path: &str, now: u64) -> Option<Reading> {
        self.store.cell().load().get(&key(path), ms(now))
    }

    fn number(&self, path: &str, now: u64) -> Option<f64> {
        let reading = self.get(path, now)?;
        match reading.value {
            Value::Number(value) if reading.freshness == Freshness::Fresh => Some(value),
            _ => None,
        }
    }

    /// Apparent 8 m/s at 45°, heading north, 5 m/s through the water, 6 m/s over ground on 030.
    fn sails(&mut self, at: u64) {
        self.says(at, ANGLE, deg(45.0));
        self.says(at, SPEED, 8.0);
        self.says(at, STW, 5.0);
        self.says(at, HEADING, 0.0);
        self.says(at, COG, deg(30.0));
        self.says(at, SOG, 6.0);
    }
}

#[test]
fn both_winds_fill_their_own_paths() {
    let mut boat = Boat::new();
    boat.sails(1000);
    boat.run(1000);
    near(
        boat.number(WATER_SPEED, 1050).unwrap(),
        5.694_862_378_062_897,
    );
    near(
        boat.number(WATER_ANGLE, 1050).unwrap(),
        1.455_197_489_874_368_7,
    );
    near(
        boat.number(GROUND_SPEED, 1050).unwrap(),
        2.696_501_562_441_498_7,
    );
    near(
        boat.number(DIRECTION, 1050).unwrap(),
        1.399_102_331_227_460_4,
    );
    near(
        boat.number(GROUND_ANGLE, 1050).unwrap(),
        1.399_102_331_227_460_4,
    );
    let water = boat.get(WATER_SPEED, 1050).unwrap();
    assert_eq!(water.source.as_str(), WATER_SOURCE);
    assert_eq!(water.received, ms(1000));
    assert_eq!(
        boat.get(DIRECTION, 1050).unwrap().source.as_str(),
        GROUND_SOURCE
    );
}

// SPEC-0142, criterion 3.
#[test]
fn a_derived_wind_is_the_engines_and_one_observation() {
    let mut boat = Boat::new();
    boat.sails(1000);
    boat.run(1000);
    let speed = boat.get(WATER_SPEED, 1050).expect("a wind speed");
    let angle = boat.get(WATER_ANGLE, 1050).expect("a wind angle");
    assert_eq!(speed.origin, StatementOrigin::Engine);
    assert_eq!(speed.observation, angle.observation);
}

#[test]
fn magnetic_heading_and_variation_give_the_heading() {
    let mut boat = Boat::new();
    boat.says(1000, ANGLE, deg(45.0));
    boat.says(1000, SPEED, 8.0);
    boat.says(1000, COG, deg(30.0));
    boat.says(1000, SOG, 6.0);
    boat.says(1000, MAGNETIC, deg(96.0));
    boat.says(1000, VARIATION, deg(4.0));
    boat.run(1000);
    near(boat.number(DIRECTION, 1050).unwrap(), 3.007_199_417_080_739);
    near(
        boat.number(GROUND_ANGLE, 1050).unwrap(),
        1.261_870_165_086_409_5,
    );
}

#[test]
fn no_water_speed_means_no_water_wind() {
    let mut boat = Boat::new();
    boat.says(1000, ANGLE, deg(45.0));
    boat.says(1000, SPEED, 8.0);
    boat.says(1000, HEADING, 0.0);
    boat.says(1000, COG, deg(30.0));
    boat.says(1000, SOG, 6.0);
    boat.run(1000);
    assert!(boat.get(WATER_SPEED, 1050).is_none());
    assert!(boat.get(WATER_ANGLE, 1050).is_none());
    assert!(boat.number(GROUND_SPEED, 1050).is_some());
}

#[test]
fn an_instrument_is_selected_and_the_computed_value_takes_over_when_it_stops() {
    let mut boat = Boat::new();
    boat.sails(1000);
    boat.from(
        1000,
        WATER_SPEED,
        "instrument",
        Report::good(Value::Number(9.0)),
    );
    boat.run(1000);
    near(boat.number(WATER_SPEED, 1050).unwrap(), 9.0);
    let sources = boat
        .store
        .cell()
        .load()
        .sources(&key(WATER_SPEED), ms(1050));
    assert!(sources.iter().any(|s| s.source.as_str() == WATER_SOURCE));
    for at in (2000..=5000).step_by(1000) {
        boat.sails(at);
        boat.run(at);
    }
    assert_eq!(
        boat.get(WATER_SPEED, 5050).unwrap().source.as_str(),
        WATER_SOURCE
    );
}

#[test]
fn a_stale_input_makes_the_computed_value_stale_no_later() {
    let mut boat = Boat::new();
    boat.sails(1000);
    boat.says(500, STW, 5.0);
    boat.run(1000);
    // The oldest input is from 1000 (the report at 500 is older than the one applied).
    assert!(boat.number(WATER_SPEED, 3000).is_some());
    assert!(boat.number(WATER_SPEED, 3001).is_none());
}

#[test]
fn the_computed_value_carries_the_time_of_its_oldest_input() {
    let mut boat = Boat::new();
    boat.sails(1000);
    boat.says(1800, ANGLE, deg(45.0));
    boat.says(1800, SPEED, 8.0);
    boat.run(1800);
    assert_eq!(boat.get(WATER_SPEED, 1850).unwrap().received, ms(1000));
    // The speed through water is gone two seconds after it was heard, and so is the wind.
    boat.says(2900, ANGLE, deg(45.0));
    boat.run(3100);
    assert!(boat.number(WATER_SPEED, 3150).is_none());
}

#[test]
fn a_void_or_suspect_input_takes_the_computed_value_away_at_once() {
    for report in [
        Report::NoValidData,
        Report::Value {
            value: Value::Number(5.0),
            quality: Quality::Suspect,
        },
    ] {
        let mut boat = Boat::new();
        boat.sails(1000);
        boat.run(1000);
        boat.from(1500, STW, "sensor", report.clone());
        boat.run(1500);
        assert!(boat.get(WATER_SPEED, 1550).is_none(), "{report:?}");
        assert!(boat.get(WATER_ANGLE, 1550).is_none(), "{report:?}");
        assert!(boat.number(GROUND_SPEED, 1550).is_some(), "{report:?}");
        // And it comes back with the input.
        boat.says(1600, STW, 5.0);
        boat.run(1600);
        assert!(boat.number(WATER_SPEED, 1650).is_some(), "{report:?}");
    }
}

#[test]
fn a_computed_value_is_never_an_input() {
    let mut boat = Boat::new();
    boat.sails(1000);
    boat.from(1000, STW, "derived:other", Report::good(Value::Number(1.0)));
    boat.run(1000);
    near(
        boat.number(WATER_SPEED, 1050).unwrap(),
        5.694_862_378_062_897,
    );
    let mut boat = Boat::new();
    boat.says(1000, ANGLE, 0.0);
    boat.says(1000, SPEED, 8.0);
    boat.from(1000, STW, "derived:other", Report::good(Value::Number(1.0)));
    boat.run(1000);
    assert!(boat.get(WATER_SPEED, 1050).is_none());
}

#[test]
fn a_tick_with_nothing_new_reports_nothing() {
    let mut boat = Boat::new();
    boat.sails(1000);
    boat.run(1000);
    let first = boat.store.cell().load();
    boat.run(1200);
    assert!(std::sync::Arc::ptr_eq(&first, &boat.store.cell().load()));
}

#[test]
fn a_failover_to_an_older_input_computes_nothing_until_it_speaks() {
    let mut boat = Boat::new();
    boat.sails(1000);
    boat.from(500, STW, "second", Report::good(Value::Number(5.0)));
    boat.run(1000);
    boat.from(1500, STW, "sensor", Report::NoValidData);
    boat.run(1500);
    boat.run(1600);
    // The second log's value is older than what the wind was last computed from.
    assert!(boat.number(WATER_SPEED, 1650).is_none());
    boat.from(1700, STW, "second", Report::good(Value::Number(5.0)));
    boat.run(1700);
    assert!(boat.number(WATER_SPEED, 1750).is_some());
}

#[test]
fn a_boat_that_stops_does_not_use_its_old_course() {
    let mut boat = Boat::new();
    boat.sails(1000);
    boat.run(1000);
    boat.says(2000, ANGLE, 0.0);
    boat.says(2000, SPEED, 8.0);
    boat.says(2000, HEADING, 0.0);
    boat.says(2000, SOG, 0.1);
    boat.run(2000);
    near(boat.number(GROUND_SPEED, 2050).unwrap(), 8.0);
    assert_eq!(boat.get(GROUND_SPEED, 2050).unwrap().received, ms(2000));
}

/// SPEC-0139, criterion 3.
#[test]
fn the_wind_the_engine_works_out_is_computed() {
    let mut boat = Boat::new();
    boat.sails(1000);
    boat.run(1000);
    let read = boat.get(WATER_SPEED, 1050).expect("a reading");
    assert_eq!(read.basis, engine_api::Basis::Computed);
}

/// SPEC-0138, criterion 7.
#[test]
fn every_path_the_wind_is_published_on_has_a_contract() {
    for path in [
        WATER_ANGLE,
        WATER_SPEED,
        DIRECTION,
        GROUND_SPEED,
        GROUND_ANGLE,
    ] {
        assert!(crate::contract::of(path).is_some(), "{path}");
    }
}
