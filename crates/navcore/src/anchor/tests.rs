//! Tests for SPEC-0106, criteria 1 to 6.

use engine_api::{Alert, Change, Condition, Monotonic, Priority, Subject};
use geodesy::{Angle, Distance, Position};

use super::*;
use crate::alerts::Alerts;

fn secs(seconds: u64) -> Monotonic {
    Monotonic::from_secs(seconds)
}

fn anchor() -> Position {
    Position::from_degrees(48.0, -4.0).expect("a position")
}

/// The position this far from the anchor on this bearing.
fn at(metres: f64, bearing: f64) -> Position {
    geodesy::geodesic::direct(
        anchor(),
        Angle::from_degrees(bearing),
        Distance::from_metres(metres),
    )
    .expect("a position")
    .end
}

fn watching() -> (Watcher, Alerts) {
    let mut watcher = Watcher::default();
    let mut alerts = Alerts::default();
    watcher.set(
        Some(Watch {
            anchor: anchor(),
            radius: 40.0,
        }),
        &mut alerts,
        secs(0),
    );
    (watcher, alerts)
}

/// One step a second at this distance, from `from` to `to`, both included.
fn stay(watcher: &mut Watcher, alerts: &mut Alerts, from: u64, to: u64, metres: Option<f64>) {
    for t in from..=to {
        watcher.step(metres.map(|m| at(m, 90.0)), alerts, secs(t));
    }
}

fn list(alerts: &Alerts) -> Vec<Alert> {
    alerts.cell().load().to_vec()
}

fn of(alerts: &Alerts, kind: &str) -> Option<Alert> {
    list(alerts).into_iter().find(|a| a.identity.kind == kind)
}

fn drag(alerts: &Alerts) -> Option<Alert> {
    of(alerts, DRAG)
}

fn blind(alerts: &Alerts) -> Option<Alert> {
    of(alerts, BLIND)
}

// Criterion 1.
#[test]
fn swinging_within_the_radius_raises_nothing() {
    let (mut watcher, mut alerts) = watching();
    for t in 0..=720 {
        let bearing = (t % 360) as f64;
        watcher.step(Some(at(39.9, bearing)), &mut alerts, secs(t));
    }
    assert_eq!(list(&alerts), []);
    assert!((watcher.distance().expect("a distance") - 39.9).abs() < 0.01);
}

// Criterion 2.
#[test]
fn ten_seconds_outside_raise_one_drag_alarm() {
    let (mut watcher, mut alerts) = watching();
    stay(&mut watcher, &mut alerts, 1, 9, Some(41.0));
    // Back inside starts it again.
    stay(&mut watcher, &mut alerts, 10, 10, Some(39.0));
    stay(&mut watcher, &mut alerts, 11, 20, Some(41.0));
    assert_eq!(list(&alerts), []);
    stay(&mut watcher, &mut alerts, 21, 60, Some(41.0));
    let alarm = drag(&alerts).expect("the drag alarm");
    assert_eq!(list(&alerts).len(), 1);
    assert_eq!(alarm.priority, Priority::Alarm);
    assert_eq!(alarm.identity.subject, Subject::OwnVessel);
    assert_eq!(alarm.identity.origin, ORIGIN);
    assert_eq!(alarm.raised, secs(21));
    let values: Vec<(&str, f64)> = alarm
        .details
        .values
        .iter()
        .map(|(name, value)| (name.as_ref(), value.round()))
        .collect();
    assert_eq!(values, [("distance", 41.0), ("radius", 40.0)]);
    assert_eq!(alarm.details.position, Some(at(41.0, 90.0)));
    let changes: Vec<Change> = alerts
        .drain_transitions()
        .iter()
        .map(|t| t.change)
        .collect();
    assert_eq!(changes, [Change::Raised]);
}

// Criterion 3.
#[test]
fn ten_seconds_back_inside_end_it() {
    let (mut watcher, mut alerts) = watching();
    stay(&mut watcher, &mut alerts, 1, 20, Some(50.0));
    stay(&mut watcher, &mut alerts, 21, 30, Some(30.0));
    assert_eq!(drag(&alerts).expect("live").condition, Condition::Active);
    stay(&mut watcher, &mut alerts, 31, 31, Some(30.0));
    assert_eq!(drag(&alerts).expect("kept").condition, Condition::Ended);
}

// Criterion 4.
#[test]
fn thirty_seconds_with_no_position_are_an_alarm_of_their_own() {
    let (mut watcher, mut alerts) = watching();
    stay(&mut watcher, &mut alerts, 1, 30, None);
    assert_eq!(list(&alerts), []);
    assert_eq!(watcher.distance(), None);
    stay(&mut watcher, &mut alerts, 31, 31, None);
    let lost = blind(&alerts).expect("blind");
    assert_eq!(lost.priority, Priority::Alarm);
    stay(&mut watcher, &mut alerts, 32, 32, Some(10.0));
    assert_eq!(blind(&alerts).expect("kept").condition, Condition::Ended);
}

#[test]
fn a_drag_alarm_with_no_position_is_unknown_and_never_ended() {
    let (mut watcher, mut alerts) = watching();
    stay(&mut watcher, &mut alerts, 1, 20, Some(50.0));
    stay(&mut watcher, &mut alerts, 21, 100, None);
    assert_eq!(drag(&alerts).expect("kept").condition, Condition::Unknown);
    assert_eq!(blind(&alerts).expect("blind").condition, Condition::Active);
    stay(&mut watcher, &mut alerts, 101, 101, Some(50.0));
    assert_eq!(drag(&alerts).expect("kept").condition, Condition::Active);
}

#[test]
fn a_position_inside_after_a_gap_ends_the_drag_only_after_ten_seconds() {
    let (mut watcher, mut alerts) = watching();
    stay(&mut watcher, &mut alerts, 1, 20, Some(50.0));
    stay(&mut watcher, &mut alerts, 21, 22, None);
    stay(&mut watcher, &mut alerts, 23, 32, Some(10.0));
    assert_eq!(drag(&alerts).expect("live").condition, Condition::Active);
    stay(&mut watcher, &mut alerts, 33, 33, Some(10.0));
    assert_eq!(drag(&alerts).expect("kept").condition, Condition::Ended);
}

// Criterion 5.
#[test]
fn an_acknowledged_drag_alarm_is_raised_afresh_twenty_metres_farther() {
    let (mut watcher, mut alerts) = watching();
    stay(&mut watcher, &mut alerts, 1, 20, Some(50.0));
    let first = drag(&alerts).expect("the alarm").id;
    alerts.acknowledge(first, "crew", secs(20)).expect("done");
    stay(&mut watcher, &mut alerts, 21, 30, Some(50.0));
    stay(&mut watcher, &mut alerts, 31, 40, Some(69.0));
    assert_eq!(drag(&alerts).expect("the same").id, first);
    stay(&mut watcher, &mut alerts, 41, 41, Some(70.5));
    let second = drag(&alerts).expect("a new one");
    assert_ne!(second.id, first);
    assert_eq!(second.acknowledged, None);
    assert_eq!(list(&alerts).len(), 1);
    // And again from where that one is acknowledged.
    alerts
        .acknowledge(second.id, "crew", secs(41))
        .expect("done");
    stay(&mut watcher, &mut alerts, 42, 50, Some(89.0));
    assert_eq!(drag(&alerts).expect("the same").id, second.id);
    stay(&mut watcher, &mut alerts, 51, 51, Some(91.0));
    assert_ne!(drag(&alerts).expect("a third").id, second.id);
}

// Criterion 6.
#[test]
fn a_stopped_watch_ends_both_and_raises_nothing_more() {
    let (mut watcher, mut alerts) = watching();
    stay(&mut watcher, &mut alerts, 1, 20, Some(50.0));
    stay(&mut watcher, &mut alerts, 21, 60, None);
    watcher.set(None, &mut alerts, secs(60));
    assert!(
        list(&alerts)
            .iter()
            .all(|a| a.condition == Condition::Ended),
        "{:?}",
        list(&alerts)
    );
    let before = list(&alerts);
    stay(&mut watcher, &mut alerts, 61, 200, None);
    stay(&mut watcher, &mut alerts, 201, 230, Some(500.0));
    assert_eq!(list(&alerts), before);
    assert_eq!(watcher.distance(), None);
}

// A new radius keeps the anchor and the alarm, and the 10 s start again.
#[test]
fn a_changed_radius_starts_the_ten_seconds_again() {
    let (mut watcher, mut alerts) = watching();
    stay(&mut watcher, &mut alerts, 1, 9, Some(50.0));
    let wider = Watch {
        anchor: anchor(),
        radius: 45.0,
    };
    watcher.set(Some(wider), &mut alerts, secs(9));
    stay(&mut watcher, &mut alerts, 10, 19, Some(50.0));
    assert_eq!(list(&alerts), []);
    stay(&mut watcher, &mut alerts, 20, 20, Some(50.0));
    assert!(drag(&alerts).is_some());
}

// Criterion 10, the pure part.
#[test]
fn a_document_that_cannot_be_read_is_blindness_at_once_and_the_watch_goes_on() {
    let (mut watcher, mut alerts) = watching();
    watcher.unreadable(true);
    stay(&mut watcher, &mut alerts, 1, 1, Some(10.0));
    assert_eq!(blind(&alerts).expect("blind").condition, Condition::Active);
    stay(&mut watcher, &mut alerts, 2, 20, Some(50.0));
    assert!(drag(&alerts).is_some());
    watcher.unreadable(false);
    stay(&mut watcher, &mut alerts, 21, 21, Some(50.0));
    assert_eq!(blind(&alerts).expect("kept").condition, Condition::Ended);
}
