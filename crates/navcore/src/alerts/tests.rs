//! Tests for SPEC-0099 and SPEC-0100.

mod producers;
mod producers_edges;
mod restore;

use std::time::Duration;

use proptest::prelude::*;

use super::*;
use crate::store::{Config, PathConfig, Report, Store};
use engine_api::Value;
use engine_api::{CourseReport, CourseSays};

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
    store.apply(secs(1), &key(POSITION), &SourceId::new("a"), value.clone());
    store.apply(secs(1), &key(POSITION), &SourceId::new("b"), value.clone());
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
fn a_lower_priority_is_an_update_that_keeps_the_acknowledgement() {
    let mut alerts = Alerts::default();
    let id = alerts
        .raise(raise(1, Priority::Alarm), secs(1))
        .expect("room");
    alerts
        .acknowledge(id, "crew", secs(2))
        .expect("acknowledged");
    alerts.drain_transitions();
    alerts.raise(raise(1, Priority::Caution), secs(3));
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
            kind: "test.condition".into(),
            subject: Subject::Target(number),
            origin: Origin::Engine("test".into()),
        },
        priority,
        details: Details::default(),
    }
}

/// A full list: `of(n)` gives the priority of the alert raised `n`th. The ids, in order.
fn full(alerts: &mut Alerts, of: impl Fn(u32) -> Priority) -> Vec<AlertId> {
    let ids = (0..u32::try_from(MAX_ALERTS).expect("small"))
        .map(|n| alerts.raise(raise(n, of(n)), secs(1)).expect("room"))
        .collect();
    alerts.drain_transitions();
    ids
}

/// The id of the alert that went for the next one raised.
fn displaced(alerts: &mut Alerts, number: u32, priority: Priority) -> AlertId {
    alerts
        .raise(raise(number, priority), secs(9))
        .expect("room");
    let gone = alerts.drain_transitions();
    assert_eq!(gone[0].change, Change::Removed);
    assert_eq!(list(alerts).len(), MAX_ALERTS);
    gone[0].alert.id
}

// SPEC-0099, criterion 12.
#[test]
fn a_more_urgent_alert_displaces_the_least_urgent_one_acknowledged_then_oldest() {
    let mut alerts = Alerts::default();
    // Alarms, then two warnings, then two cautions.
    let ids = full(&mut alerts, |n| match n {
        252 | 253 => Priority::Warning,
        254 | 255 => Priority::Caution,
        _ => Priority::Alarm,
    });
    alerts
        .acknowledge(ids[253], "crew", secs(2))
        .expect("acknowledged");
    alerts.drain_transitions();
    assert_eq!(displaced(&mut alerts, 1000, Priority::Emergency), ids[254]);
    assert_eq!(displaced(&mut alerts, 1001, Priority::Alarm), ids[255]);
    assert_eq!(displaced(&mut alerts, 1002, Priority::Alarm), ids[253]);
    assert_eq!(displaced(&mut alerts, 1003, Priority::Alarm), ids[252]);
    assert_eq!(alerts.raise(raise(1004, Priority::Alarm), secs(9)), None);
    assert_eq!(displaced(&mut alerts, 1005, Priority::Emergency), ids[0]);
}

// SPEC-0099, criterion 12: never for one of the same priority.
#[test]
fn a_full_list_of_emergencies_refuses_another() {
    let mut alerts = Alerts::default();
    full(&mut alerts, |_| Priority::Emergency);
    assert_eq!(
        alerts.raise(raise(1000, Priority::Emergency), secs(2)),
        None
    );
    assert_eq!(alerts.refused(), 1);
}

// SPEC-0099, criterion 13.
#[test]
fn refusals_are_published() {
    let mut alerts = Alerts::default();
    let cell = alerts.refused_cell();
    full(&mut alerts, |_| Priority::Emergency);
    assert_eq!(*cell.load(), 0);
    alerts.raise(raise(1000, Priority::Alarm), secs(2));
    alerts.raise(raise(1000, Priority::Alarm), secs(3));
    assert_eq!(*cell.load(), 2);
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
    assert_eq!(alerts.raise(raise(1002, Priority::Caution), secs(5)), None);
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
        calls in proptest::collection::vec((0u8..6, 0u32..400, any::<u64>()), 0..900),
    ) {
        let mut alerts = Alerts::default();
        for (call, number, at) in calls {
            let at = Monotonic::from_nanos(at);
            let identity = raise(number, Priority::Caution).identity;
            match call {
                0 => { alerts.raise(raise(number, Priority::Warning), at); }
                1 => alerts.end(&identity, at),
                2 => alerts.unknown(&identity, at),
                3 => { let _ = alerts.acknowledge(AlertId(u64::from(number)), "x", at); }
                4 => { let _ = alerts.silence(AlertId(u64::from(number)), "x", at); }
                _ => alerts.tick(at),
            }
            prop_assert!(list(&alerts).len() <= MAX_ALERTS);
        }
        prop_assert!(alerts.drain_transitions().len() <= MAX_TRANSITIONS);
    }
}

fn raised(alerts: &mut Alerts, priority: Priority, at: u64) -> AlertId {
    let id = alerts.raise(raise(1, priority), secs(at)).expect("room");
    alerts.drain_transitions();
    id
}

// SPEC-0100, criterion 1.
#[test]
fn a_silence_lasts_thirty_seconds_and_is_no_acknowledgement() {
    let mut alerts = Alerts::default();
    let id = raised(&mut alerts, Priority::Alarm, 1);
    assert_eq!(alerts.silence(id, "crew", secs(2)), Ok(()));
    let silence = Silence {
        actor: "crew".to_owned(),
        at: secs(2),
        until: secs(32),
    };
    assert_eq!(only(&alerts).silence, Some(silence));
    alerts.tick(Monotonic::from_millis(31_999));
    assert!(only(&alerts).silence.is_some());
    alerts.tick(secs(32));
    let alert = only(&alerts);
    assert_eq!(alert.silence, None);
    assert_eq!(alert.condition, Condition::Active);
    assert_eq!(alert.acknowledged, None);
    assert_eq!(
        changes(&mut alerts),
        [Change::Silenced, Change::SilenceEnded]
    );
}

#[test]
fn silencing_again_starts_the_time_again() {
    let mut alerts = Alerts::default();
    let id = raised(&mut alerts, Priority::Emergency, 1);
    alerts.silence(id, "crew", secs(2)).expect("silenced");
    alerts.silence(id, "crew", secs(20)).expect("silenced");
    alerts.tick(secs(40));
    assert_eq!(only(&alerts).silence.map(|s| s.until), Some(secs(50)));
    assert_eq!(changes(&mut alerts), [Change::Silenced, Change::Silenced]);
}

// Criterion 2.
#[test]
fn what_cannot_be_silenced_says_why() {
    let mut alerts = Alerts::default();
    let id = raised(&mut alerts, Priority::Alarm, 1);
    assert_eq!(
        alerts.silence(AlertId(99), "crew", secs(2)),
        Err(NotSilenced::NoSuchAlert)
    );
    alerts
        .acknowledge(id, "crew", secs(2))
        .expect("acknowledged");
    alerts.drain_transitions();
    assert_eq!(
        alerts.silence(id, "crew", secs(3)),
        Err(NotSilenced::Acknowledged)
    );
    let other = alerts
        .raise(raise(2, Priority::Alarm), secs(4))
        .expect("room");
    alerts.end(&raise(2, Priority::Alarm).identity, secs(5));
    alerts.drain_transitions();
    assert_eq!(
        alerts.silence(other, "crew", secs(6)),
        Err(NotSilenced::Ended)
    );
    assert_eq!(changes(&mut alerts), []);
}

// Criterion 3.
#[test]
fn acknowledging_or_ending_takes_the_silence_without_a_transition_of_its_own() {
    let mut alerts = Alerts::default();
    let id = raised(&mut alerts, Priority::Alarm, 1);
    alerts.silence(id, "crew", secs(2)).expect("silenced");
    alerts
        .acknowledge(id, "crew", secs(3))
        .expect("acknowledged");
    assert_eq!(only(&alerts).silence, None);
    let other = alerts
        .raise(raise(2, Priority::Alarm), secs(4))
        .expect("room");
    alerts.silence(other, "crew", secs(5)).expect("silenced");
    alerts.end(&raise(2, Priority::Alarm).identity, secs(6));
    alerts.tick(secs(100));
    assert!(list(&alerts).iter().all(|a| a.silence.is_none()));
    assert_eq!(
        changes(&mut alerts),
        [
            Change::Silenced,
            Change::Acknowledged,
            Change::Raised,
            Change::Silenced,
            Change::Ended
        ]
    );
}

// Criterion 4.
#[test]
fn an_unacknowledged_warning_becomes_an_alarm_after_five_minutes() {
    let mut alerts = Alerts::default();
    let id = raised(&mut alerts, Priority::Warning, 1);
    alerts.tick(secs(300));
    assert_eq!(only(&alerts).priority, Priority::Warning);
    alerts.silence(id, "crew", secs(290)).expect("silenced");
    alerts.tick(secs(301));
    let alert = only(&alerts);
    assert_eq!(alert.priority, Priority::Alarm);
    assert_eq!(alert.escalated, Some(secs(301)));
    assert_eq!(alert.changed, secs(301));
    assert_eq!(alert.silence, None);
    alerts.tick(secs(10_000));
    assert_eq!(only(&alerts).priority, Priority::Alarm);
    assert_eq!(
        changes(&mut alerts),
        [Change::Silenced, Change::SilenceEnded, Change::Escalated]
    );
}

#[test]
fn a_warning_whose_producer_cannot_tell_still_escalates() {
    let mut alerts = Alerts::default();
    raised(&mut alerts, Priority::Warning, 1);
    alerts.unknown(&raise(1, Priority::Warning).identity, secs(2));
    alerts.tick(secs(301));
    let alert = only(&alerts);
    assert_eq!(
        (alert.priority, alert.condition),
        (Priority::Alarm, Condition::Unknown)
    );
}

// Criterion 5.
#[test]
fn what_is_taken_in_time_a_caution_and_a_device_warning_do_not_escalate() {
    let mut alerts = Alerts::default();
    let id = raised(&mut alerts, Priority::Warning, 1);
    alerts
        .acknowledge(id, "crew", secs(2))
        .expect("acknowledged");
    alerts.raise(raise(2, Priority::Caution), secs(1));
    let mut device = raise(3, Priority::Warning);
    device.identity.origin = Origin::Device {
        source: "engine".into(),
        id: 7,
    };
    alerts.raise(device, secs(1));
    alerts.drain_transitions();
    alerts.tick(secs(3600));
    let priorities: Vec<Priority> = list(&alerts).iter().map(|a| a.priority).collect();
    assert_eq!(
        priorities,
        [Priority::Warning, Priority::Caution, Priority::Warning]
    );
    assert_eq!(changes(&mut alerts), []);
}

// Criterion 6.
#[test]
fn a_higher_priority_from_the_producer_takes_the_acknowledgement_away() {
    let mut alerts = Alerts::default();
    let id = raised(&mut alerts, Priority::Warning, 1);
    alerts
        .acknowledge(id, "crew", secs(2))
        .expect("acknowledged");
    alerts.drain_transitions();
    alerts.raise(raise(1, Priority::Alarm), secs(3));
    let alert = only(&alerts);
    assert_eq!(
        (alert.priority, alert.acknowledged),
        (Priority::Alarm, None)
    );
    assert_eq!(alert.escalated, Some(secs(3)));
    assert_eq!(changes(&mut alerts), [Change::Escalated]);
    alerts
        .acknowledge(id, "crew", secs(4))
        .expect("acknowledged");
    alerts.raise(raise(1, Priority::Warning), secs(5));
    let alert = only(&alerts);
    assert_eq!(alert.priority, Priority::Warning);
    assert!(alert.acknowledged.is_some());
    assert_eq!(
        changes(&mut alerts),
        [Change::Acknowledged, Change::Updated]
    );
}

// Criterion 7.
#[test]
fn an_escalation_by_time_holds_until_the_alert_ends() {
    let mut alerts = Alerts::default();
    let identity = raise(1, Priority::Warning).identity;
    let id = raised(&mut alerts, Priority::Warning, 1);
    alerts.tick(secs(301));
    alerts.drain_transitions();
    alerts.raise(raise(1, Priority::Warning), secs(302));
    assert_eq!(only(&alerts).priority, Priority::Alarm);
    assert_eq!(changes(&mut alerts), []);
    alerts.end(&identity, secs(303));
    assert_eq!(only(&alerts).priority, Priority::Alarm);
    alerts.raise(raise(1, Priority::Warning), secs(400));
    let alert = only(&alerts);
    assert_eq!((alert.id, alert.priority), (id, Priority::Warning));
    assert_eq!(alert.escalated, None);
    alerts.tick(secs(699));
    assert_eq!(only(&alerts).priority, Priority::Warning);
    alerts.tick(secs(700));
    assert_eq!(only(&alerts).priority, Priority::Alarm);
}

// Criterion 8.
#[test]
fn a_new_value_ends_the_silence_of_a_source_caution() {
    let mut alerts = Alerts::default();
    replaced(&mut alerts, 1);
    let id = only(&alerts).id;
    alerts.silence(id, "crew", secs(2)).expect("silenced");
    alerts.drain_transitions();
    // The same value again changes nothing.
    replaced(&mut alerts, 3);
    assert!(only(&alerts).silence.is_some());
    let event = changed(SPEED, "a", Some("b"), ChangeReason::Timeout);
    alerts.observe(&[event], &[], secs(4));
    assert_eq!(only(&alerts).silence, None);
    assert_eq!(
        changes(&mut alerts),
        [Change::SilenceEnded, Change::Updated]
    );
}

// Criterion 9.
#[test]
fn the_same_calls_and_ticks_give_the_same_transitions() {
    let run = || {
        let mut alerts = Alerts::default();
        let id = alerts
            .raise(raise(1, Priority::Warning), secs(1))
            .expect("room");
        alerts.silence(id, "crew", secs(2)).expect("silenced");
        alerts.tick(secs(40));
        alerts.tick(secs(400));
        (list(&alerts), alerts.drain_transitions())
    };
    assert_eq!(run(), run());
}

// Criterion 11.
#[test]
fn the_five_minutes_start_when_the_alert_becomes_a_warning() {
    let mut alerts = Alerts::default();
    raised(&mut alerts, Priority::Caution, 1);
    alerts.raise(raise(1, Priority::Warning), secs(1000));
    alerts.tick(secs(1299));
    assert_eq!(only(&alerts).priority, Priority::Warning);
    alerts.tick(secs(1300));
    assert_eq!(only(&alerts).priority, Priority::Alarm);
}

// Criterion 11: an alarm that its producer lowers starts its 5 minutes as a warning.
#[test]
fn an_alarm_lowered_to_a_warning_gets_five_minutes_again() {
    let mut alerts = Alerts::default();
    raised(&mut alerts, Priority::Alarm, 1);
    alerts.raise(raise(1, Priority::Warning), secs(1000));
    alerts.tick(secs(1299));
    assert_eq!(only(&alerts).priority, Priority::Warning);
    alerts.tick(secs(1300));
    assert_eq!(only(&alerts).priority, Priority::Alarm);
}

// Criterion 7: the producer's lower priority still lowers what time escalated.
#[test]
fn a_producer_lowers_an_alert_that_time_escalated() {
    let mut alerts = Alerts::default();
    raised(&mut alerts, Priority::Warning, 1);
    alerts.tick(secs(301));
    alerts.drain_transitions();
    alerts.raise(raise(1, Priority::Caution), secs(302));
    assert_eq!(only(&alerts).priority, Priority::Caution);
    assert_eq!(changes(&mut alerts), [Change::Updated]);
}

// Criterion 6, silenced.
#[test]
fn a_higher_priority_ends_a_silence() {
    let mut alerts = Alerts::default();
    let id = raised(&mut alerts, Priority::Warning, 1);
    alerts.silence(id, "crew", secs(2)).expect("silenced");
    alerts.drain_transitions();
    alerts.raise(raise(1, Priority::Alarm), secs(3));
    assert_eq!(only(&alerts).silence, None);
    assert_eq!(
        changes(&mut alerts),
        [Change::SilenceEnded, Change::Escalated]
    );
}

/// A store with the position and speed from `a`, behind `b` in the order of preference once the
/// crew says so, and the manager that watches it.
fn two_sources() -> (Store, Alerts, impl Fn(&[&str]) -> Config) {
    let config = |order: &[&str]| {
        let mut config = Config::new();
        for path in [POSITION, SPEED] {
            let settings = PathConfig::new(Duration::from_secs(5))
                .expect("a timeout")
                .with_priority(order.iter().map(|&name| SourceId::new(name)).collect());
            config = config.with_path(key(path), settings);
        }
        config
    };
    (Store::new(config(&["a", "b"])), Alerts::default(), config)
}

fn send(store: &mut Store, paths: &[&str], source: &str, at: u64) {
    for path in paths {
        let value = Report::good(Value::Number(1.0));
        store.apply(secs(at), &key(path), &SourceId::new(source), value);
    }
}

fn run(store: &mut Store, alerts: &mut Alerts, at: u64) {
    store.tick(secs(at));
    alerts.observe(&store.drain_events(), &[], secs(at));
}

// SPEC-0099, criterion 11.
#[test]
fn a_recovered_source_that_the_crew_no_longer_prefers_ends_its_caution() {
    let (mut store, mut alerts, config) = two_sources();
    let both = [POSITION, SPEED];
    send(&mut store, &both, "a", 1);
    send(&mut store, &both, "b", 1);
    run(&mut store, &mut alerts, 1);
    send(&mut store, &both, "b", 7);
    run(&mut store, &mut alerts, 7);
    let lost = only(&alerts);
    assert_eq!(lost.details.keys.len(), 2);
    store.reconfigure(config(&["b", "a"]));
    // Only the position comes back: the source has not recovered.
    for at in 8..=20 {
        send(&mut store, &[POSITION], "a", at);
        send(&mut store, &both, "b", at);
        run(&mut store, &mut alerts, at);
    }
    assert_eq!(only(&alerts).condition, Condition::Active);
    // Now the speed too, but with a gap before the failback time of 5 s is over.
    for at in [21, 22, 23, 29, 30, 31, 32, 33] {
        send(&mut store, &both, "a", at);
        send(&mut store, &both, "b", at);
        run(&mut store, &mut alerts, at);
        assert_eq!(only(&alerts).condition, Condition::Active, "{at}");
    }
    send(&mut store, &both, "a", 34);
    send(&mut store, &both, "b", 34);
    run(&mut store, &mut alerts, 34);
    let ended = only(&alerts);
    assert_eq!(ended.condition, Condition::Ended);
    // It still says what took over, and the recovery is told once.
    assert_eq!(ended.details, lost.details);
    for at in 35..=45 {
        send(&mut store, &both, "a", at);
        send(&mut store, &both, "b", at);
        store.tick(secs(at));
        assert_eq!(store.drain_events(), [], "{at}");
    }
}

// Criterion 11: every value of the caution at once. One that recovered and stopped again counts no
// longer.
#[test]
fn values_that_recover_at_different_times_do_not_end_the_caution() {
    let (mut store, mut alerts, config) = two_sources();
    let both = [POSITION, SPEED];
    send(&mut store, &both, "a", 1);
    send(&mut store, &both, "b", 1);
    run(&mut store, &mut alerts, 1);
    send(&mut store, &both, "b", 7);
    run(&mut store, &mut alerts, 7);
    store.reconfigure(config(&["b", "a"]));
    let phases: [&[&str]; 3] = [&[POSITION], &[SPEED], &both];
    for (phase, paths) in phases.into_iter().enumerate() {
        for step in 0..12 {
            let at = 8 + phase as u64 * 12 + step;
            send(&mut store, paths, "a", at);
            send(&mut store, &both, "b", at);
            run(&mut store, &mut alerts, at);
            let ended = only(&alerts).condition == Condition::Ended;
            // Only once both have been back together for the failback time. The speed has
            // been back since the second phase began.
            assert_eq!(ended, phase == 2 && step >= 5, "{at}");
        }
    }
}

// Criterion 11: one value, lost with nothing in its place, then heard while another is preferred.
#[test]
fn a_caution_about_one_value_ends_on_recovery() {
    let (mut store, mut alerts, config) = two_sources();
    send(&mut store, &[POSITION], "a", 1);
    run(&mut store, &mut alerts, 1);
    run(&mut store, &mut alerts, 7);
    send(&mut store, &[POSITION], "b", 8);
    run(&mut store, &mut alerts, 8);
    store.reconfigure(config(&["b", "a"]));
    for at in 9..=14 {
        send(&mut store, &[POSITION], "a", at);
        send(&mut store, &[POSITION], "b", at);
        run(&mut store, &mut alerts, at);
    }
    assert_eq!(only(&alerts).condition, Condition::Ended);
}

// Criterion 11: values that follow the position (SPEC-0063) are part of the recovery.
#[test]
fn values_that_follow_the_position_recover_with_it() {
    let paths = [POSITION, SPEED, COURSE];
    let config = |order: [&str; 2]| {
        let mut config = Config::new();
        for path in paths {
            let settings = PathConfig::new(Duration::from_secs(5))
                .expect("a timeout")
                .with_priority(order.map(SourceId::new).to_vec());
            config = config.with_path(key(path), settings);
        }
        for path in [SPEED, COURSE] {
            config = config
                .with_following(key(path), key(POSITION))
                .expect("a follower");
        }
        config
    };
    let mut store = Store::new(config(["a", "b"]));
    let mut alerts = Alerts::default();
    send(&mut store, &paths, "a", 1);
    send(&mut store, &paths, "b", 1);
    run(&mut store, &mut alerts, 1);
    send(&mut store, &paths, "b", 7);
    run(&mut store, &mut alerts, 7);
    assert_eq!(only(&alerts).details.keys.len(), 3);
    store.reconfigure(config(["b", "a"]));
    for at in 8..=14 {
        send(&mut store, &paths, "a", at);
        send(&mut store, &paths, "b", at);
        run(&mut store, &mut alerts, at);
    }
    assert_eq!(only(&alerts).condition, Condition::Ended);
}

// Criterion 11: the received course is a value of the caution like any other, and a source is
// remembered as lost after its sender has been dropped.
#[test]
fn a_caution_with_the_received_course_waits_for_the_course_too() {
    let (mut store, mut alerts, config) = two_sources();
    let course = |store: &mut Store, sender: &str, at: u64| {
        let says = CourseSays {
            destination: Some("WPT1".into()),
            leg: Some(0),
            ..CourseSays::default()
        };
        let statement = CourseReport {
            source: SourceId::new(&format!("{sender}:RMB")),
            says: Some(says),
        };
        store.apply_course(secs(at), &SourceId::new(sender), statement);
    };
    send(&mut store, &[POSITION], "a", 1);
    send(&mut store, &[POSITION], "b", 1);
    course(&mut store, "a", 1);
    run(&mut store, &mut alerts, 1);
    for at in 7..=80 {
        send(&mut store, &[POSITION], "b", at);
        course(&mut store, "b", at);
        run(&mut store, &mut alerts, at);
    }
    assert_eq!(only(&alerts).details.keys.len(), 2);
    store.reconfigure(config(&["b", "a"]));
    // The position alone is not enough.
    for at in 81..=90 {
        send(&mut store, &[POSITION], "a", at);
        send(&mut store, &[POSITION], "b", at);
        course(&mut store, "b", at);
        run(&mut store, &mut alerts, at);
    }
    assert_eq!(only(&alerts).condition, Condition::Active);
    for at in 91..=97 {
        send(&mut store, &[POSITION], "a", at);
        send(&mut store, &[POSITION], "b", at);
        course(&mut store, "a", at);
        course(&mut store, "b", at);
        run(&mut store, &mut alerts, at);
        let ended = only(&alerts).condition == Condition::Ended;
        assert_eq!(ended, at >= 96, "{at}");
    }
}

// SPEC-0109, criterion 10: a flood of calls does not refuse a distress while something can make room.
#[test]
fn a_distress_call_finds_room_among_ended_alerts_and_taken_cautions() {
    let mut alerts = Alerts::default();
    let call = |mmsi: u32, priority| Raise {
        identity: Identity {
            kind: "dsc.safety".into(),
            subject: Subject::Target(mmsi),
            origin: Origin::Engine("dsc".into()),
        },
        priority,
        details: Details::default(),
    };
    for mmsi in 0..MAX_ALERTS as u32 {
        let id = alerts
            .raise(call(mmsi, Priority::Caution), secs(1))
            .unwrap();
        if mmsi == 0 {
            alerts.acknowledge(id, "crew", secs(1)).unwrap();
        }
    }
    alerts.end(&call(1, Priority::Caution).identity, secs(2));
    for mmsi in [1000, 1001] {
        let raised = alerts.raise(call(mmsi, Priority::Emergency), secs(3));
        assert!(raised.is_some(), "{mmsi}");
    }
}

#[test]
fn an_emergency_takes_the_room_of_a_caution_nobody_has_taken() {
    let mut alerts = Alerts::default();
    let call = |mmsi: u32, priority| Raise {
        identity: Identity {
            kind: "dsc.safety".into(),
            subject: Subject::Target(mmsi),
            origin: Origin::Engine("dsc".into()),
        },
        priority,
        details: Details::default(),
    };
    for mmsi in 0..MAX_ALERTS as u32 {
        alerts
            .raise(call(mmsi, Priority::Caution), secs(1))
            .unwrap();
    }
    assert!(
        alerts
            .raise(call(1000, Priority::Caution), secs(2))
            .is_none()
    );
    assert!(
        alerts
            .raise(call(1001, Priority::Emergency), secs(3))
            .is_some()
    );
    let gone = Subject::Target(0);
    assert!(!list(&alerts).iter().any(|a| a.identity.subject == gone));
}

// SPEC-0100, criterion 12.
#[test]
fn the_times_the_user_set_are_the_ones_that_count() {
    let mut alerts = Alerts::default();
    alerts.set_times(Times {
        silence: Duration::from_secs(60),
        escalate_after: Duration::from_secs(90),
    });
    let id = alerts
        .raise(raise(1, Priority::Warning), secs(10))
        .expect("room");
    alerts.silence(id, "crew", secs(10)).expect("silenced");
    let silence = only(&alerts).silence.expect("a silence");
    assert_eq!(silence.until, secs(70));
    alerts.tick(secs(99));
    assert_eq!(only(&alerts).priority, Priority::Warning);
    alerts.tick(secs(100));
    assert_eq!(only(&alerts).priority, Priority::Alarm);
}

// SPEC-0100, criterion 12: a change reaches a warning that is waiting.
#[test]
fn a_shorter_time_counts_for_a_warning_that_is_already_waiting() {
    let mut alerts = Alerts::default();
    alerts
        .raise(raise(1, Priority::Warning), secs(0))
        .expect("room");
    alerts.tick(secs(100));
    assert_eq!(only(&alerts).priority, Priority::Warning);
    alerts.set_times(Times {
        escalate_after: Duration::from_secs(60),
        ..Times::default()
    });
    alerts.tick(secs(101));
    assert_eq!(only(&alerts).priority, Priority::Alarm);
}
