//! Tests for SPEC-0099.

use std::time::Duration;

use proptest::prelude::*;

use super::*;
use crate::store::{Config, PathConfig, Report, Store, Value};

const POSITION: &str = "navigation.position";
const SPEED: &str = "navigation.speedOverGround";
const COURSE: &str = "navigation.courseOverGroundTrue";

fn secs(seconds: u64) -> Monotonic {
    Monotonic::from_secs(seconds)
}

fn key(path: &str) -> Key {
    Key::own(path).expect("a path")
}

fn changed(path: &str, from: &str, to: Option<&str>, reason: ChangeReason) -> SourceChanged {
    SourceChanged {
        key: key(path),
        from: Some(SourceId::new(from)),
        to: to.map(SourceId::new),
        reason,
        at: secs(1),
    }
}

fn back(path: &str, to: &str, reason: ChangeReason) -> SourceChanged {
    SourceChanged {
        key: key(path),
        from: None,
        to: Some(SourceId::new(to)),
        reason,
        at: secs(1),
    }
}

fn list(alerts: &Alerts) -> Vec<Alert> {
    alerts.cell().load().to_vec()
}

fn only(alerts: &Alerts) -> Alert {
    let mut list = list(alerts);
    assert_eq!(list.len(), 1, "{list:?}");
    list.remove(0)
}

fn changes(alerts: &mut Alerts) -> Vec<Change> {
    alerts
        .drain_transitions()
        .iter()
        .map(|t| t.change)
        .collect()
}

fn replaced(alerts: &mut Alerts, at: u64) {
    let event = changed(POSITION, "a", Some("b"), ChangeReason::Timeout);
    alerts.observe(&[event], &[], secs(at));
}

fn returned(alerts: &mut Alerts, at: u64) {
    let event = changed(POSITION, "b", Some("a"), ChangeReason::Failback);
    alerts.observe(&[event], &[], secs(at));
}

// Criterion 1, with a real store.
#[test]
fn a_failover_of_the_position_raises_one_caution_that_is_acknowledged_once() {
    let settings = PathConfig::new(Duration::from_secs(5))
        .expect("a timeout")
        .with_priority(vec![SourceId::new("a"), SourceId::new("b")]);
    let mut store = Store::new(Config::new().with_path(key(POSITION), settings));
    let mut alerts = Alerts::default();
    let value = Report::good(Value::Number(1.0));
    let tick = |store: &mut Store, alerts: &mut Alerts, at: u64| {
        store.tick(secs(at));
        alerts.observe(&store.drain_events(), &[], secs(at));
    };
    store.apply(secs(1), &key(POSITION), &SourceId::new("a"), value);
    store.apply(secs(1), &key(POSITION), &SourceId::new("b"), value);
    tick(&mut store, &mut alerts, 1);
    assert_eq!(list(&alerts), []);
    store.apply(secs(7), &key(POSITION), &SourceId::new("b"), value);
    tick(&mut store, &mut alerts, 7);
    let alert = only(&alerts);
    assert_eq!(alert.identity.kind, SOURCE_REPLACED);
    assert_eq!(alert.identity.subject, Subject::Source("a".into()));
    assert_eq!(alert.identity.origin, STORE);
    assert_eq!(alert.priority, Priority::Caution);
    assert_eq!(alert.condition, Condition::Active);
    assert_eq!(alert.raised, secs(7));
    assert_eq!(
        alert.details.keys.get(&key(POSITION)),
        Some(&Some(SourceId::new("b")))
    );
    assert_eq!(alerts.acknowledge(alert.id, "crew", secs(8)), Ok(()));
    assert_eq!(
        alerts.acknowledge(alert.id, "other", secs(9)),
        Err(NotAcknowledged::Already)
    );
    let alert = only(&alerts);
    assert_eq!(
        alert.acknowledged,
        Some(Acknowledgement {
            actor: "crew".to_owned(),
            at: secs(8)
        })
    );
    assert_eq!(
        alerts.acknowledge(AlertId(99), "crew", secs(9)),
        Err(NotAcknowledged::NoSuchAlert)
    );
}

// Criterion 2.
#[test]
fn the_only_source_with_no_valid_data_is_lost() {
    let mut alerts = Alerts::default();
    let event = changed(POSITION, "a", None, ChangeReason::NoValidData);
    alerts.observe(&[event], &[], secs(1));
    let alert = only(&alerts);
    assert_eq!(alert.identity.kind, SOURCE_LOST);
    assert_eq!(alert.details.keys.get(&key(POSITION)), Some(&None));
}

// Criterion 3.
#[test]
fn one_source_of_three_values_is_one_alert_raised_once() {
    let mut alerts = Alerts::default();
    let events = [POSITION, SPEED, COURSE].map(|p| changed(p, "a", None, ChangeReason::Timeout));
    alerts.observe(&events, &[], secs(1));
    assert_eq!(only(&alerts).details.keys.len(), 3);
    assert_eq!(changes(&mut alerts), [Change::Raised]);
    // A later value of the same source is added to it.
    let event = changed("navigation.headingTrue", "a", None, ChangeReason::Timeout);
    alerts.observe(&[event], &[], secs(2));
    assert_eq!(only(&alerts).details.keys.len(), 4);
    assert_eq!(changes(&mut alerts), [Change::Updated]);
}

// Criterion 4.
#[test]
fn the_return_of_the_source_ends_the_condition() {
    let mut alerts = Alerts::default();
    replaced(&mut alerts, 1);
    let id = only(&alerts).id;
    returned(&mut alerts, 2);
    let alert = only(&alerts);
    assert_eq!(alert.condition, Condition::Ended);
    assert_eq!(alert.ended, Some(secs(2)));
    // Lost again before anyone saw it: the same alert.
    replaced(&mut alerts, 3);
    let alert = only(&alerts);
    assert_eq!(
        (alert.id, alert.condition, alert.ended),
        (id, Condition::Active, None)
    );
    assert_eq!(
        changes(&mut alerts),
        [Change::Raised, Change::Ended, Change::Returned]
    );
    alerts
        .acknowledge(id, "crew", secs(4))
        .expect("acknowledged");
    returned(&mut alerts, 5);
    assert_eq!(list(&alerts), []);
    // A new one after that.
    replaced(&mut alerts, 6);
    assert_ne!(only(&alerts).id, id);
}

#[test]
fn an_ended_alert_that_is_acknowledged_goes() {
    let mut alerts = Alerts::default();
    replaced(&mut alerts, 1);
    let id = only(&alerts).id;
    returned(&mut alerts, 2);
    alerts
        .acknowledge(id, "crew", secs(3))
        .expect("acknowledged");
    assert_eq!(list(&alerts), []);
}

#[test]
fn a_source_with_nothing_in_its_place_that_comes_back_ends_it() {
    let mut alerts = Alerts::default();
    alerts.observe(
        &[changed(POSITION, "a", None, ChangeReason::Timeout)],
        &[],
        secs(1),
    );
    alerts.observe(&[back(POSITION, "a", ChangeReason::Selected)], &[], secs(2));
    assert_eq!(only(&alerts).condition, Condition::Ended);
}

// Criterion 5.
#[test]
fn changes_that_lose_nothing_raise_nothing() {
    let mut alerts = Alerts::default();
    let events = [
        changed(POSITION, "b", Some("a"), ChangeReason::Failback),
        back(SPEED, "a", ChangeReason::Selected),
        changed(COURSE, "a", Some("b"), ChangeReason::Followed),
        changed(POSITION, "a", Some("b"), ChangeReason::Reconfigured),
        changed(
            SPEED,
            "derived:true-wind-water",
            None,
            ChangeReason::Timeout,
        ),
        SourceChanged {
            key: Key::new(Context::Other("mmsi".into()), key(SPEED).path),
            ..changed(SPEED, "a", None, ChangeReason::Timeout)
        },
    ];
    alerts.observe(&events, &[], secs(1));
    assert_eq!(list(&alerts), []);
}

#[test]
fn a_connection_that_is_taken_away_is_no_loss_and_ends_its_alerts() {
    let mut alerts = Alerts::default();
    alerts.observe(
        &[changed(
            POSITION,
            "nmea0183:a:GGA",
            Some("nmea0183:b:GGA"),
            ChangeReason::Timeout,
        )],
        &[],
        secs(1),
    );
    let gone = ["nmea0183:a:".to_owned()];
    alerts.observe(
        &[changed(
            SPEED,
            "nmea0183:a:RMC",
            None,
            ChangeReason::NoValidData,
        )],
        &gone,
        secs(2),
    );
    assert_eq!(only(&alerts).condition, Condition::Ended);
}

// Criterion 3 with a real store: speed and course follow the position (SPEC-0063).
#[test]
fn the_values_that_follow_the_position_are_named_in_its_caution() {
    let settings = || PathConfig::new(Duration::from_secs(5)).expect("a timeout");
    let mut config = Config::new();
    for path in [POSITION, SPEED, COURSE] {
        config = config.with_path(key(path), settings());
    }
    for path in [SPEED, COURSE] {
        config = config
            .with_following(key(path), key(POSITION))
            .expect("follows");
    }
    let mut store = Store::new(config);
    let mut alerts = Alerts::default();
    for path in [POSITION, SPEED, COURSE] {
        let value = Report::good(Value::Number(1.0));
        store.apply(secs(1), &key(path), &SourceId::new("a"), value);
    }
    for at in [1, 7] {
        store.tick(secs(at));
        alerts.observe(&store.drain_events(), &[], secs(at));
    }
    let alert = only(&alerts);
    assert_eq!(alert.identity.kind, SOURCE_LOST);
    assert_eq!(alert.details.keys.len(), 3);
}

#[test]
fn a_followed_value_is_named_in_the_caution_of_its_own_source_only() {
    let mut alerts = Alerts::default();
    let events = [
        changed(POSITION, "a", Some("b"), ChangeReason::Timeout),
        changed(SPEED, "a", None, ChangeReason::Followed),
        changed(COURSE, "c", Some("b"), ChangeReason::Followed),
    ];
    alerts.observe(&events, &[], secs(1));
    let alert = only(&alerts);
    // The followed speed has nothing in its place, so the source counts as lost.
    assert_eq!(alert.identity.kind, SOURCE_LOST);
    assert_eq!(alert.details.keys.len(), 2);
    assert_eq!(alert.details.keys.get(&key(SPEED)), Some(&None));
}

#[test]
fn a_returned_alert_names_only_what_is_lost_now() {
    let mut alerts = Alerts::default();
    replaced(&mut alerts, 1);
    returned(&mut alerts, 2);
    let event = changed(SPEED, "a", Some("b"), ChangeReason::Timeout);
    alerts.observe(&[event], &[], secs(3));
    let keys = only(&alerts).details.keys;
    assert_eq!(keys.keys().collect::<Vec<_>>(), [&key(SPEED)]);
}

#[test]
fn another_value_of_the_source_does_not_end_the_caution() {
    let mut alerts = Alerts::default();
    replaced(&mut alerts, 1);
    alerts.observe(&[back(SPEED, "a", ChangeReason::Selected)], &[], secs(2));
    assert_eq!(only(&alerts).condition, Condition::Active);
}

#[test]
fn an_unknown_that_ends_and_is_acknowledged_goes() {
    let mut alerts = Alerts::default();
    let identity = raise(1, Priority::Alarm).identity;
    let id = alerts
        .raise(raise(1, Priority::Alarm), secs(1))
        .expect("room");
    alerts
        .acknowledge(id, "crew", secs(2))
        .expect("acknowledged");
    alerts.unknown(&identity, secs(3));
    alerts.end(&identity, secs(4));
    assert_eq!(list(&alerts), []);
    // What has ended does not turn unknown.
    alerts
        .raise(raise(1, Priority::Alarm), secs(5))
        .expect("room");
    alerts.end(&identity, secs(6));
    alerts.unknown(&identity, secs(7));
    assert_eq!(only(&alerts).condition, Condition::Ended);
}

#[test]
fn a_new_priority_is_an_update_that_keeps_the_acknowledgement() {
    let mut alerts = Alerts::default();
    let id = alerts
        .raise(raise(1, Priority::Caution), secs(1))
        .expect("room");
    alerts
        .acknowledge(id, "crew", secs(2))
        .expect("acknowledged");
    alerts.drain_transitions();
    alerts.raise(raise(1, Priority::Alarm), secs(3));
    assert_eq!(changes(&mut alerts), [Change::Updated]);
    assert!(only(&alerts).acknowledged.is_some());
}

#[test]
fn an_acknowledged_alarm_makes_no_room() {
    let mut alerts = Alerts::default();
    for n in 0..u32::try_from(MAX_ALERTS).expect("small") {
        let id = alerts
            .raise(raise(n, Priority::Alarm), secs(1))
            .expect("room");
        alerts
            .acknowledge(id, "crew", secs(1))
            .expect("acknowledged");
    }
    assert_eq!(alerts.raise(raise(1000, Priority::Alarm), secs(2)), None);
}

#[test]
fn a_new_loss_shows_again_on_an_acknowledged_caution() {
    let mut alerts = Alerts::default();
    replaced(&mut alerts, 1);
    let id = only(&alerts).id;
    alerts
        .acknowledge(id, "crew", secs(2))
        .expect("acknowledged");
    alerts.drain_transitions();
    // The same value again is nothing new.
    replaced(&mut alerts, 3);
    assert!(only(&alerts).acknowledged.is_some());
    let event = changed(SPEED, "a", Some("b"), ChangeReason::Timeout);
    alerts.observe(&[event], &[], secs(4));
    let alert = only(&alerts);
    assert_eq!((alert.id, alert.acknowledged), (id, None));
    assert_eq!(alert.details.keys.len(), 2);
    assert_eq!(changes(&mut alerts), [Change::Updated]);
}

#[test]
fn a_source_replaced_for_one_value_and_lost_for_another_is_one_alert() {
    let mut alerts = Alerts::default();
    let events = [
        changed(POSITION, "a", Some("b"), ChangeReason::Timeout),
        changed(SPEED, "a", None, ChangeReason::Timeout),
    ];
    alerts.observe(&events, &[], secs(1));
    let alert = only(&alerts);
    assert_eq!(alert.identity.kind, SOURCE_LOST);
    assert_eq!(alert.details.keys.len(), 2);
}

#[test]
fn the_source_that_took_over_is_kept_current() {
    let mut alerts = Alerts::default();
    replaced(&mut alerts, 1);
    alerts.drain_transitions();
    let now = |alerts: &Alerts| list(alerts)[0].details.keys.get(&key(POSITION)).cloned();
    // b fails in turn, first to c, then to nothing.
    let event = changed(POSITION, "b", Some("c"), ChangeReason::Timeout);
    alerts.observe(&[event], &[], secs(2));
    assert_eq!(now(&alerts), Some(Some(SourceId::new("c"))));
    let event = changed(POSITION, "c", None, ChangeReason::Timeout);
    alerts.observe(&[event], &[], secs(3));
    assert_eq!(now(&alerts), Some(None));
    // Another source turns up.
    alerts.observe(&[back(POSITION, "d", ChangeReason::Selected)], &[], secs(4));
    assert_eq!(now(&alerts), Some(Some(SourceId::new("d"))));
    assert_eq!(list(&alerts)[0].changed, secs(4));
}

#[test]
fn an_ended_caution_is_left_as_it_was() {
    let mut alerts = Alerts::default();
    replaced(&mut alerts, 1);
    returned(&mut alerts, 2);
    let before = only(&alerts);
    let event = changed(POSITION, "a", Some("c"), ChangeReason::Failback);
    alerts.observe(&[event], &[], secs(3));
    assert_eq!(only(&alerts), before);
}

fn raise(number: u32, priority: Priority) -> Raise {
    Raise {
        identity: Identity {
            kind: "test.condition",
            subject: Subject::Target(number),
            origin: Origin::Engine("test"),
        },
        priority,
        details: Details::default(),
    }
}

// Criterion 6.
#[test]
fn a_full_list_drops_the_ended_then_the_acknowledged_cautions_then_refuses() {
    let mut alerts = Alerts::default();
    let mut ids = Vec::new();
    for n in 0..u32::try_from(MAX_ALERTS).expect("small") {
        ids.push(
            alerts
                .raise(raise(n, Priority::Caution), secs(1))
                .expect("room"),
        );
    }
    alerts.end(&raise(7, Priority::Caution).identity, secs(2));
    alerts
        .acknowledge(ids[3], "crew", secs(2))
        .expect("acknowledged");
    alerts.drain_transitions();
    alerts
        .raise(raise(1000, Priority::Alarm), secs(3))
        .expect("room");
    let gone = alerts.drain_transitions();
    assert_eq!(
        (gone[0].change, gone[0].alert.id),
        (Change::Removed, ids[7])
    );
    alerts
        .raise(raise(1001, Priority::Alarm), secs(4))
        .expect("room");
    assert_eq!(alerts.drain_transitions()[0].alert.id, ids[3]);
    assert_eq!(alerts.raise(raise(1002, Priority::Alarm), secs(5)), None);
    assert_eq!(alerts.refused(), 1);
    assert_eq!(list(&alerts).len(), MAX_ALERTS);
    // One already there is still updated.
    assert!(
        alerts
            .raise(raise(1000, Priority::Emergency), secs(6))
            .is_some()
    );
}

#[test]
fn only_the_newest_transitions_wait() {
    let mut alerts = Alerts::default();
    let identity = raise(1, Priority::Caution).identity;
    for n in 0..600 {
        alerts.raise(raise(1, Priority::Caution), secs(n));
        alerts.end(&identity, secs(n));
    }
    let waiting = alerts.drain_transitions();
    assert_eq!(waiting.len(), MAX_TRANSITIONS);
    assert_eq!(alerts.dropped_transitions(), 1200 - MAX_TRANSITIONS as u64);
    assert_eq!(waiting.last().expect("one").sequence, 1200);
}

// Criterion 7.
#[test]
fn the_same_events_give_the_same_alerts() {
    let run = || {
        let mut alerts = Alerts::default();
        replaced(&mut alerts, 1);
        alerts.observe(
            &[changed(SPEED, "c", None, ChangeReason::Timeout)],
            &[],
            secs(2),
        );
        returned(&mut alerts, 3);
        (list(&alerts), alerts.drain_transitions())
    };
    assert_eq!(run(), run());
}

// Criterion 8.
#[test]
fn the_transitions_of_a_failover_come_in_order() {
    let mut alerts = Alerts::default();
    replaced(&mut alerts, 1);
    let id = only(&alerts).id;
    alerts
        .acknowledge(id, "crew", secs(2))
        .expect("acknowledged");
    returned(&mut alerts, 3);
    let transitions = alerts.drain_transitions();
    let changes: Vec<Change> = transitions.iter().map(|t| t.change).collect();
    assert_eq!(
        changes,
        [
            Change::Raised,
            Change::Acknowledged,
            Change::Ended,
            Change::Removed
        ]
    );
    assert!(
        transitions
            .windows(2)
            .all(|w| w[0].sequence < w[1].sequence)
    );
}

// Criterion 9.
#[test]
fn unknown_is_not_ended() {
    let mut alerts = Alerts::default();
    let identity = raise(1, Priority::Alarm).identity;
    let id = alerts
        .raise(raise(1, Priority::Alarm), secs(1))
        .expect("room");
    alerts.unknown(&identity, secs(2));
    assert_eq!(only(&alerts).condition, Condition::Unknown);
    alerts
        .acknowledge(id, "crew", secs(3))
        .expect("acknowledged");
    assert_eq!(only(&alerts).condition, Condition::Unknown);
    assert_eq!(alerts.raise(raise(1, Priority::Alarm), secs(4)), Some(id));
    assert_eq!(only(&alerts).condition, Condition::Active);
    // Saying the same again changes nothing.
    alerts.drain_transitions();
    alerts.raise(raise(1, Priority::Alarm), secs(5));
    assert_eq!(changes(&mut alerts), []);
    assert_eq!(only(&alerts).changed, secs(4));
    // Ending what is not there, or what has ended, does nothing.
    alerts.end(&raise(2, Priority::Alarm).identity, secs(6));
    assert_eq!(changes(&mut alerts), []);
}

proptest! {
    // Criterion 10.
    #[test]
    fn no_sequence_of_calls_exceeds_a_limit(
        calls in proptest::collection::vec((0u8..4, 0u32..400, any::<u64>()), 0..900),
    ) {
        let mut alerts = Alerts::default();
        for (call, number, at) in calls {
            let at = Monotonic::from_nanos(at);
            let identity = raise(number, Priority::Caution).identity;
            match call {
                0 => { alerts.raise(raise(number, Priority::Warning), at); }
                1 => alerts.end(&identity, at),
                2 => alerts.unknown(&identity, at),
                _ => { let _ = alerts.acknowledge(AlertId(u64::from(number)), "x", at); }
            }
            prop_assert!(list(&alerts).len() <= MAX_ALERTS);
        }
        prop_assert!(alerts.drain_transitions().len() <= MAX_TRANSITIONS);
    }
}
