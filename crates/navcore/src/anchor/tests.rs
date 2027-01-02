//! Tests for SPEC-0106, criteria 1 to 6.

use engine_api::{Alert, AnchorSector, Change, Condition, Monotonic, Priority, Subject};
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
            sector: None,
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
        sector: None,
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

// Criterion 2: reports that are slower than a value stays fresh.
#[test]
fn a_gap_does_not_start_the_ten_seconds_outside_again() {
    let (mut watcher, mut alerts) = watching();
    for t in (0..100).step_by(8) {
        stay(&mut watcher, &mut alerts, t, t + 4, Some(300.0));
        stay(&mut watcher, &mut alerts, t + 5, t + 7, None);
        assert_eq!(drag(&alerts).is_some(), t >= 8, "at {t}");
    }
    assert_eq!(blind(&alerts), None);
}

#[test]
fn a_position_inside_between_gaps_starts_them_again() {
    let (mut watcher, mut alerts) = watching();
    for t in (0..200).step_by(20) {
        stay(&mut watcher, &mut alerts, t, t, Some(50.0));
        stay(&mut watcher, &mut alerts, t + 1, t + 7, None);
        stay(&mut watcher, &mut alerts, t + 8, t + 8, Some(10.0));
        stay(&mut watcher, &mut alerts, t + 9, t + 19, None);
    }
    assert_eq!(list(&alerts), []);
}

#[test]
fn a_long_gap_is_not_time_within() {
    let (mut watcher, mut alerts) = watching();
    stay(&mut watcher, &mut alerts, 1, 20, Some(50.0));
    stay(&mut watcher, &mut alerts, 21, 21, Some(10.0));
    stay(&mut watcher, &mut alerts, 22, 80, None);
    stay(&mut watcher, &mut alerts, 81, 90, Some(10.0));
    assert_ne!(drag(&alerts).expect("live").condition, Condition::Ended);
    stay(&mut watcher, &mut alerts, 91, 91, Some(10.0));
    assert_eq!(drag(&alerts).expect("kept").condition, Condition::Ended);
}

// Criterion 5.
#[test]
fn an_acknowledgement_with_no_position_counts_from_the_last_one() {
    let (mut watcher, mut alerts) = watching();
    stay(&mut watcher, &mut alerts, 1, 20, Some(50.0));
    stay(&mut watcher, &mut alerts, 21, 60, None);
    let first = drag(&alerts).expect("the alarm").id;
    alerts.acknowledge(first, "crew", secs(60)).expect("done");
    stay(&mut watcher, &mut alerts, 61, 61, Some(300.0));
    let second = drag(&alerts).expect("a new one");
    assert_ne!(second.id, first);
    assert_eq!(second.acknowledged, None);
}

// Criteria 4 and 10: the two reasons for blindness.
#[test]
fn another_reason_for_blindness_raises_an_acknowledged_alarm_afresh() {
    let (mut watcher, mut alerts) = watching();
    watcher.unreadable(true);
    stay(&mut watcher, &mut alerts, 1, 1, Some(10.0));
    let first = blind(&alerts).expect("blind").id;
    alerts.acknowledge(first, "crew", secs(1)).expect("done");
    stay(&mut watcher, &mut alerts, 2, 31, None);
    assert_eq!(blind(&alerts).expect("the same").id, first);
    stay(&mut watcher, &mut alerts, 32, 32, None);
    let second = blind(&alerts).expect("a new one");
    assert_ne!(second.id, first);
    assert_eq!(second.acknowledged, None);
    // And it stays quiet once taken, while nothing new happens.
    alerts
        .acknowledge(second.id, "crew", secs(32))
        .expect("done");
    stay(&mut watcher, &mut alerts, 33, 100, None);
    assert_eq!(blind(&alerts).expect("the same").id, second.id);
    watcher.unreadable(false);
    stay(&mut watcher, &mut alerts, 101, 101, None);
    watcher.unreadable(true);
    stay(&mut watcher, &mut alerts, 102, 102, None);
    assert_ne!(blind(&alerts).expect("a third").id, second.id);
}

fn over_sector(from: f64, to: f64) -> (Watcher, Alerts) {
    let mut watcher = Watcher::default();
    let mut alerts = Alerts::default();
    watcher.set(
        Some(Watch {
            anchor: anchor(),
            radius: 40.0,
            sector: Some(AnchorSector {
                from: from.to_radians(),
                to: to.to_radians(),
            }),
        }),
        &mut alerts,
        secs(0),
    );
    (watcher, alerts)
}

fn held(at_metres: f64, bearing: f64, from: f64, to: f64) -> bool {
    let (mut watcher, mut alerts) = over_sector(from, to);
    for t in 0..=20 {
        watcher.step(Some(at(at_metres, bearing)), &mut alerts, secs(t));
    }
    drag(&alerts).is_none()
}

// SPEC-0347, criteria 1 and 2.
#[test]
fn a_boat_outside_the_sector_is_outside() {
    // From north-east to south-east.
    assert!(held(30.0, 90.0, 45.0, 135.0));
    assert!(!held(30.0, 270.0, 45.0, 135.0));
    assert!(!held(30.0, 20.0, 45.0, 135.0));
    assert!(!held(50.0, 90.0, 45.0, 135.0));
    assert!(held(9.0, 270.0, 45.0, 135.0));
    // Through north.
    assert!(held(30.0, 0.0, 315.0, 45.0));
    assert!(!held(30.0, 180.0, 315.0, 45.0));
}

// SPEC-0347, criterion 4: the widths a sector may have.
#[test]
fn a_sector_is_from_10_to_350_degrees_wide() {
    let sector = |width: f64| AnchorSector {
        from: 0.0,
        to: width.to_radians(),
    };
    for width in [10.5, 180.0, 349.5] {
        assert!(sector_in_range(sector(width)), "{width}");
    }
    for width in [0.0, 9.0, 351.0, f64::NAN] {
        assert!(!sector_in_range(sector(width)), "{width}");
    }
}

// SPEC-0347, criteria 5 and 6: the reach of a straight rode.
#[test]
fn the_suggested_radius_is_the_reach_of_the_rode() {
    // sqrt(50² - 30²) is 40, and 5 m for the position.
    assert_eq!(suggested_radius(50.0, 30.0, None), Some(45.0));
    assert_eq!(suggested_radius(50.0, 30.0, Some(3.0)), Some(48.0));
    // Less water, as at a low tide: farther.
    assert!(suggested_radius(50.0, 20.0, None) > suggested_radius(50.0, 30.0, None));
    assert_eq!(suggested_radius(30.0, 30.0, None), None);
    assert_eq!(suggested_radius(f64::NAN, 3.0, None), None);
    assert_eq!(suggested_radius(2000.0, 3.0, None), Some(MAX_RADIUS));
}
