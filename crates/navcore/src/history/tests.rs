#![allow(clippy::expect_used, clippy::panic)]

use std::time::Duration;

use engine_api::{Angle, Basis, Key, Motion, Path, Position, Quality, SourceId, Value};

use super::*;
use crate::store::{Config, Report, Store};
use engine_api::{KindReport, MotionReport, Replaces, TargetReport};

const SHIP: u32 = 211_000_001;
const OF_SHIP: Tracked = Tracked::Target(SHIP);
const HOUR: u64 = 3600;

fn secs(seconds: u64) -> Monotonic {
    Monotonic::from_secs(seconds)
}

fn ais() -> SourceId {
    SourceId::new("nmea0183:own:AIVDM")
}

fn gps() -> SourceId {
    SourceId::new("nmea0183:gps:GPRMC")
}

fn place(latitude: f64) -> Position {
    Position::from_degrees(latitude, 5.0).expect("a position")
}

/// A report of a ship going north.
fn moving(latitude: Option<f64>, speed: Option<f64>, course: Option<f64>) -> TargetReport {
    TargetReport {
        kind: Some(KindReport::Is(engine_api::Kind::ClassA)),
        motion: Some(MotionReport {
            motion: Motion {
                position: latitude.map(place),
                speed,
                course: course.map(Angle::from_degrees),
                ..Motion::new(Duration::from_secs(60))
            },
            outdated: false,
            second: None,
            replaces: Replaces::Always,
        }),
        ..TargetReport::default()
    }
}

fn hear(store: &mut Store, second: u64, latitude: f64) {
    let report = moving(Some(latitude), Some(5.0), Some(0.0));
    // The store refuses what is far ahead of its last look.
    store.tick(secs(second));
    store.apply_target(secs(second), SHIP, &ais(), report);
}

fn say(store: &mut Store, second: u64, path: &str, value: Value) {
    let key = Key::own(path).expect("a path");
    let report = Report::Value {
        value,
        quality: Quality::Good,
    };
    store.tick(secs(second));
    store.apply(secs(second), &key, &gps(), report);
}

fn whole(store: &Store, of: Tracked) -> Vec<TrackPoint> {
    store
        .history()
        .track(of, Monotonic::ZERO, secs(u64::from(u32::MAX)))
}

fn latitudes(points: &[TrackPoint]) -> Vec<f64> {
    points
        .iter()
        .map(|p| (p.position.latitude_degrees() * 1000.0).round() / 1000.0)
        .collect()
}

fn path(name: &str) -> Path {
    Path::new(name).expect("a path")
}

// Criteria 1 and 2.
#[test]
fn reports_of_a_target_make_its_track() {
    let mut store = Store::new(Config::new());
    for (second, latitude) in [(100, 50.0), (105, 50.001), (110, 50.002), (125, 50.003)] {
        hear(&mut store, second, latitude);
    }
    let track = whole(&store, OF_SHIP);
    assert_eq!(latitudes(&track), [50.0, 50.002, 50.003]);
    let first = track.first().expect("a point");
    assert_eq!(first.at, secs(100));
    assert_eq!(first.speed, Some(5.0));
    assert_eq!(first.course, Some(Angle::from_degrees(0.0)));
    assert_eq!(first.source, ais());
    assert_eq!(first.quality, Quality::Good);
    assert_eq!(first.basis, Basis::Measured);
    let some = store.history().track(OF_SHIP, secs(110), secs(120));
    assert_eq!(latitudes(&some), [50.002]);
}

// Criterion 3.
#[test]
fn a_point_is_kept_for_an_hour() {
    let mut store = Store::new(Config::new());
    hear(&mut store, 100, 50.0);
    hear(&mut store, 200, 50.001);
    store.tick(secs(100 + HOUR + 1));
    assert_eq!(latitudes(&whole(&store, OF_SHIP)), [50.001]);
    store.tick(secs(200 + HOUR + 1));
    assert_eq!(whole(&store, OF_SHIP), []);
}

fn point(second: u64) -> Point {
    Point {
        point: TrackPoint {
            at: secs(second),
            position: place(50.0),
            speed: None,
            course: None,
            turn: None,
            source: ais(),
            quality: Quality::Good,
            basis: Basis::Measured,
            fix: None,
        },
        until: secs(second + 60),
    }
}

fn sample(second: u64) -> Sample {
    Sample {
        at: secs(second),
        value: Value::Number(1.0),
        source: gps(),
        quality: Quality::Good,
        basis: Basis::Measured,
        spread: None,
    }
}

fn points(history: &History, of: Tracked) -> usize {
    history
        .track(of, Monotonic::ZERO, secs(u64::from(u32::MAX)))
        .len()
}

// Criterion 4: a target, then all targets, the one heard longest ago first.
#[test]
fn the_tracks_of_targets_are_bounded() {
    let mut history = History::default();
    for index in 0..=MAX_TARGET_POINTS as u64 {
        history.target(secs(index * 10), 1, Some(point(index * 10)));
    }
    assert_eq!(points(&history, Tracked::Target(1)), MAX_TARGET_POINTS);

    let mut history = History::default();
    let full = (MAX_ALL_TARGET_POINTS / MAX_TARGET_POINTS) as u32;
    for index in 0..MAX_TARGET_POINTS as u64 {
        for mmsi in 1..=full {
            history.target(secs(index * 10), mmsi, Some(point(index * 10)));
        }
    }
    let late = 4000;
    let room = MAX_ALL_TARGET_POINTS - MAX_TARGET_POINTS * full as usize;
    history.target(secs(late), 1, Some(point(late)));
    for index in 0..=room as u64 {
        history.target(
            secs(late + index * 10),
            9999,
            Some(point(late + index * 10)),
        );
    }
    let total: usize = (1..=full)
        .chain([9999])
        .map(|mmsi| points(&history, Tracked::Target(mmsi)))
        .sum();
    assert!(total <= MAX_ALL_TARGET_POINTS, "{total}");
    assert_eq!(points(&history, Tracked::Target(2)), 0);
    assert_eq!(points(&history, Tracked::Target(1)), MAX_TARGET_POINTS);
}

// Criterion 4: a path, then all paths, the longest first; and the own track.
#[test]
fn own_samples_are_bounded() {
    let mut history = History::default();
    let everything = |history: &History, name: &str| {
        history.values(&path(name), Monotonic::ZERO, secs(u64::from(u32::MAX)))
    };
    for second in 0..=MAX_OWN_POINTS as u64 {
        history.value(&path("a.long"), sample(second));
        history.own(secs(second), Some(point(second)));
    }
    assert_eq!(everything(&history, "a.long").len(), MAX_OWN_POINTS);
    assert_eq!(points(&history, Tracked::OwnVessel), MAX_OWN_POINTS);

    let others = MAX_ALL_SAMPLES / MAX_OWN_POINTS;
    for other in 0..others {
        for second in 0..3590 {
            history.value(&path(&format!("b.p{other}")), sample(second));
        }
    }
    let total: usize = (0..others)
        .map(|other| everything(&history, &format!("b.p{other}")).len())
        .sum::<usize>()
        + everything(&history, "a.long").len();
    assert_eq!(total, MAX_ALL_SAMPLES);
    assert!(everything(&history, "a.long").len() < MAX_OWN_POINTS);
}

// Criterion 5.
#[test]
fn own_values_and_track_come_from_fresh_selected_values() {
    let mut store = Store::new(Config::new());
    let speed = path("navigation.speedOverGround");
    say(
        &mut store,
        10,
        "navigation.position",
        Value::Position(place(50.0)),
    );
    say(
        &mut store,
        10,
        "navigation.speedOverGround",
        Value::Number(3.0),
    );
    say(
        &mut store,
        10,
        "navigation.courseOverGroundTrue",
        Value::Number(0.0),
    );
    // Seen again and again, kept once.
    for second in 10..30 {
        store.tick(secs(second));
    }
    say(
        &mut store,
        100,
        "navigation.speedOverGround",
        Value::Number(4.0),
    );
    store.tick(secs(101));

    let samples = store.history().values(&speed, Monotonic::ZERO, secs(200));
    let heard: Vec<_> = samples.iter().map(|s| (s.at, s.value.clone())).collect();
    assert_eq!(
        heard,
        [
            (secs(10), Value::Number(3.0)),
            (secs(100), Value::Number(4.0))
        ]
    );
    assert_eq!(samples.first().map(|s| s.source.clone()), Some(gps()));
    let track = whole(&store, Tracked::OwnVessel);
    assert_eq!(latitudes(&track), [50.0]);
    assert_eq!(track.first().and_then(|p| p.speed), Some(3.0));
}

// Criterion 5: the own transponder's target has no track of its own.
#[test]
fn the_own_transponder_has_no_track() {
    let mut store = Store::new(Config::new());
    store.set_own_mmsi(Some(SHIP));
    hear(&mut store, 100, 50.0);
    assert_eq!(whole(&store, OF_SHIP), []);
}

// Criterion 6.
#[test]
fn the_past_is_what_was_still_fresh_then() {
    let mut store = Store::new(Config::new());
    hear(&mut store, 100, 50.0);
    hear(&mut store, 300, 50.001);
    let at = |second| store.history().known(OF_SHIP, secs(second), secs(400));
    let latitude = |known| match known {
        Known::Recorded(point) => Some(latitudes(&[point])),
        _ => None,
    };
    assert_eq!(latitude(at(99)), None);
    assert_eq!(latitude(at(130)), Some(vec![50.0]));
    assert_eq!(latitude(at(200)), None);
    assert_eq!(latitude(at(360)), Some(vec![50.001]));
    assert_eq!(latitude(at(361)), None);
}

// Criterion 7.
#[test]
fn the_future_is_predicted_from_a_fresh_motion() {
    let mut store = Store::new(Config::new());
    hear(&mut store, 100, 50.0);
    let history = store.history();
    let Known::Predicted(predicted) = history.known(OF_SHIP, secs(460), secs(120)) else {
        panic!("no prediction");
    };
    // 360 s at 5 m/s is 1800 m north, 0.01618 of a degree at 50°.
    assert_eq!(predicted.at, secs(460));
    assert!((predicted.position.latitude_degrees() - 50.01618).abs() < 1e-4);
    assert!((predicted.position.longitude_degrees() - 5.0).abs() < 1e-9);
    assert_eq!(predicted.from.at, secs(100));
    // Past the horizon, and from a report that is no longer fresh.
    assert_eq!(
        history.known(OF_SHIP, secs(101 + HOUR), secs(120)),
        Known::Nothing
    );
    assert_eq!(history.known(OF_SHIP, secs(460), secs(161)), Known::Nothing);
}

// Criterion 7: speed and course.
#[test]
fn a_prediction_needs_a_speed_and_a_course_unless_still() {
    let ask = |speed, course| {
        let mut store = Store::new(Config::new());
        store.apply_target(secs(100), SHIP, &ais(), moving(Some(50.0), speed, course));
        store.tick(secs(100));
        store.history().known(OF_SHIP, secs(200), secs(100))
    };
    assert_eq!(ask(None, Some(0.0)), Known::Nothing);
    assert_eq!(ask(Some(5.0), None), Known::Nothing);
    let Known::Predicted(still) = ask(Some(0.05), None) else {
        panic!("no prediction");
    };
    assert_eq!(still.position, place(50.0));
}

// Criterion 7: a report with no position ends the prediction.
#[test]
fn a_lost_position_is_not_predicted() {
    let mut store = Store::new(Config::new());
    hear(&mut store, 100, 50.0);
    store.apply_target(secs(105), SHIP, &ais(), moving(None, Some(5.0), Some(0.0)));
    store.tick(secs(105));
    assert_eq!(
        store.history().known(OF_SHIP, secs(200), secs(105)),
        Known::Nothing
    );
}

// Criterion 8.
#[test]
fn asking_for_a_prediction_keeps_nothing() {
    let mut store = Store::new(Config::new());
    say(
        &mut store,
        100,
        "navigation.position",
        Value::Position(place(50.0)),
    );
    say(
        &mut store,
        100,
        "navigation.speedOverGround",
        Value::Number(3.0),
    );
    say(
        &mut store,
        100,
        "navigation.courseOverGroundTrue",
        Value::Number(0.0),
    );
    store.tick(secs(101));
    let before = whole(&store, Tracked::OwnVessel);
    let key = Key::own("navigation.position").expect("a path");
    let known = store
        .history()
        .known(Tracked::OwnVessel, secs(400), secs(101));
    assert!(matches!(known, Known::Predicted(_)), "{known:?}");
    assert_eq!(whole(&store, Tracked::OwnVessel), before);
    store.tick(secs(102));
    let reading = store.cell().load().get(&key, secs(102)).expect("a reading");
    assert_eq!(reading.value, Value::Position(place(50.0)));
}

// Criteria 5 and 6: a source that says it has no valid data ends what it said, at once.
#[test]
fn a_position_that_is_void_is_neither_current_nor_predicted() {
    let mut store = Store::new(Config::new());
    say(
        &mut store,
        100,
        "navigation.position",
        Value::Position(place(50.0)),
    );
    say(
        &mut store,
        100,
        "navigation.speedOverGround",
        Value::Number(3.0),
    );
    say(
        &mut store,
        100,
        "navigation.courseOverGroundTrue",
        Value::Number(0.0),
    );
    store.tick(secs(101));
    let key = Key::own("navigation.position").expect("a path");
    store.apply(secs(102), &key, &gps(), Report::NoValidData);
    store.tick(secs(103));
    let known = |second| {
        let at = secs(second);
        store.history().known(Tracked::OwnVessel, at, secs(103))
    };
    assert!(matches!(known(101), Known::Recorded(_)));
    assert_eq!(known(104), Known::Nothing);
    assert_eq!(known(103), Known::Nothing);
}

/// A target at 50 degrees north heading north at 10 m/s, turning `rate` radians a second.
fn turning(rate: Option<f64>) -> History {
    let mut history = History::default();
    let mut report = point(100);
    report.point.speed = Some(10.0);
    report.point.course = Some(Angle::from_radians(0.0));
    report.point.turn = rate;
    report.until = secs(100 + HOUR);
    history.target(secs(100), SHIP, Some(report));
    history
}

fn expected(history: &History, after: u64) -> Position {
    match history.known(OF_SHIP, secs(100 + after), secs(100)) {
        Known::Predicted(predicted) => predicted.position,
        other => panic!("{other:?}"),
    }
}

// Criterion 10: a turn to starboard takes the prediction east, and it ends after a minute.
#[test]
fn a_reported_turn_bends_the_prediction_for_a_minute() {
    // A quarter turn in a minute.
    let history = turning(Some(std::f64::consts::FRAC_PI_2 / 60.0));
    let straight = turning(None);
    let at = expected(&history, 60);
    assert!(at.longitude_degrees() > expected(&straight, 60).longitude_degrees());
    assert!(at.latitude_degrees() < expected(&straight, 60).latitude_degrees());
    // A quarter circle of 600 m of arc ends about 382 m north and east of the start.
    let north = (at.latitude_degrees() - 50.0) * 111_229.0;
    assert!((north - 382.0).abs() < 5.0, "{north}");
    // After the minute it runs straight east: no more north, more east.
    let later = expected(&history, 120);
    assert!((later.latitude_degrees() - at.latitude_degrees()).abs() < 1e-4);
    assert!(later.longitude_degrees() > at.longitude_degrees() + 0.005);
}

// Criterion 10: without a rate the line is straight, as before.
#[test]
fn no_rate_is_a_straight_line() {
    let at = expected(&turning(None), 600);
    assert!((at.longitude_degrees() - place(50.0).longitude_degrees()).abs() < 1e-9);
}

const DAY: Duration = Duration::from_secs(86_400);

/// Says a value and looks at it, so that it is remembered.
fn note(store: &mut Store, second: u64, path: &str, value: Value) {
    say(store, second, path, value);
    store.tick(secs(second + 1));
}

fn kept_a_day() -> Store {
    let mut store = Store::new(Config::new());
    store.history_mut().set_lengths(KEPT_FOR, DAY);
    store.history_mut().save_older();
    store
}

// SPEC-0166, criterion 1.
#[test]
fn older_points_are_one_a_minute() {
    let mut store = kept_a_day();
    for second in (100..=400).step_by(10) {
        hear(&mut store, second, 50.0 + second as f64 / 1e5);
    }
    assert_eq!(whole(&store, OF_SHIP).len(), 31);
    store.tick(secs(2 * HOUR));
    let times: Vec<u64> = whole(&store, OF_SHIP)
        .iter()
        .map(|point| point.at.as_nanos() / 1_000_000_000)
        .collect();
    assert_eq!(times, [100, 160, 220, 280, 340, 400]);
    store.tick(secs(400 + 86_400 + 1));
    assert_eq!(whole(&store, OF_SHIP), []);
}

// SPEC-0166, criterion 2.
#[test]
fn a_minute_of_numbers_keeps_its_last_least_greatest_and_mean() {
    let mut store = kept_a_day();
    for (second, value) in [(100, 2.0), (120, 6.0), (140, 4.0), (200, 1.0)] {
        say(
            &mut store,
            second,
            "navigation.speedOverGround",
            Value::Number(value),
        );
        note(
            &mut store,
            second,
            "navigation.headingTrue",
            Value::Number(value),
        );
    }
    store.tick(secs(2 * HOUR));
    let all = |name: &str| {
        store
            .history()
            .values(&path(name), Monotonic::ZERO, secs(u64::from(u32::MAX)))
    };
    let speed = all("navigation.speedOverGround");
    assert_eq!(speed.len(), 2);
    let first = speed.first().expect("a sample");
    assert_eq!(first.value, Value::Number(4.0));
    let spread = first.spread.expect("a spread");
    assert_eq!((spread.min, spread.max, spread.mean), (2.0, 6.0, 4.0));
    // A direction wraps around and has no mean.
    let heading = all("navigation.headingTrue");
    assert_eq!(heading.first().and_then(|sample| sample.spread), None);
}

// SPEC-0166, criterion 3.
#[test]
fn an_older_point_holds_until_the_next_unless_there_was_a_gap() {
    let mut store = kept_a_day();
    for second in (100..=220).step_by(10) {
        hear(&mut store, second, 50.0);
    }
    hear(&mut store, 1000, 51.0);
    store.tick(secs(2 * HOUR));
    let now = secs(2 * HOUR);
    let at = |second| store.history().known(OF_SHIP, secs(second), now);
    assert!(matches!(at(130), Known::Recorded(point) if point.at == secs(100)));
    assert_eq!(at(600), Known::Nothing);
}

// SPEC-0166, criteria 4 and 5.
#[test]
fn what_is_saved_comes_back_and_nothing_is_saved_without_an_older_tier() {
    let mut store = kept_a_day();
    for second in (100..=200).step_by(10) {
        hear(&mut store, second, 50.0);
        note(
            &mut store,
            second,
            "navigation.speedOverGround",
            Value::Number(3.0),
        );
    }
    store.tick(secs(400));
    let kept = store.history_mut().take_unsaved(true);
    let mut again = kept_a_day();
    again.history_mut().restore(kept.clone());
    again.tick(secs(400));
    assert_eq!(whole(&again, OF_SHIP).len(), 2);
    let speed = path("navigation.speedOverGround");
    let samples = again.history().values(&speed, Monotonic::ZERO, secs(400));
    assert_eq!(samples.len(), 2);
    // Put back, it is not given out to be saved again.
    assert_eq!(again.history_mut().take_unsaved(true), []);

    let mut none = Store::new(Config::new());
    none.history_mut().save_older();
    hear(&mut none, 100, 50.0);
    assert_eq!(none.history_mut().take_unsaved(true), []);
    none.history_mut().restore(kept);
    assert_eq!(whole(&none, OF_SHIP).len(), 1);
}
