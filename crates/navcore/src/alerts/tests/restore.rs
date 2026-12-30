//! SPEC-0214, criteria 1 to 5: the manager takes back the alerts that were saved.

use engine_api::{Alert, AlertId, Condition, Monotonic, Priority};

use super::*;

fn anchor() -> Identity {
    Identity {
        kind: "anchor.drag".into(),
        subject: Subject::OwnVessel,
        origin: Origin::Engine("anchor".into()),
    }
}

fn raised(identity: Identity, priority: Priority) -> Raise {
    Raise {
        identity,
        priority,
        details: Details::default(),
    }
}

fn restart(before: &Alerts, at: u64) -> Alerts {
    let mut after = Alerts::default();
    after.restore(before.cell().load().to_vec(), before.last_id(), secs(at));
    after
}

fn one(alerts: &Alerts) -> Alert {
    let list = alerts.cell().load();
    assert_eq!(list.len(), 1, "{list:?}");
    list[0].clone()
}

// Criterion 1.
#[test]
fn a_restored_alert_keeps_its_id_priority_times_and_acknowledgement() {
    for acknowledged in [false, true] {
        let mut before = Alerts::default();
        let id = before.raise(raised(anchor(), Priority::Alarm), secs(10));
        if acknowledged {
            before.acknowledge(id.unwrap(), "crew", secs(12)).unwrap();
        }
        let was = one(&before);
        let is = one(&restart(&before, 100));
        assert_eq!(is.id, was.id);
        assert_eq!(is.priority, was.priority);
        assert_eq!(is.raised, was.raised);
        assert_eq!(is.ended, was.ended);
        assert_eq!(is.acknowledged, was.acknowledged);
    }
}

// Criterion 1.
#[test]
fn a_new_alert_gets_an_id_that_was_never_used() {
    let mut before = Alerts::default();
    let first = before
        .raise(raised(anchor(), Priority::Alarm), secs(1))
        .unwrap();
    before.acknowledge(first, "crew", secs(2)).unwrap();
    before.end(&anchor(), secs(3));
    assert!(before.cell().load().is_empty());
    let mut after = restart(&before, 100);
    let next = after.raise(raised(anchor(), Priority::Alarm), secs(101));
    assert_eq!(next, Some(AlertId(first.0 + 1)));
}

// Criterion 2.
#[test]
fn an_active_alert_is_unknown_until_it_is_said_again_and_is_then_the_same() {
    let mut before = Alerts::default();
    let id = before.raise(raised(anchor(), Priority::Alarm), secs(1));
    let mut after = restart(&before, 100);
    assert_eq!(one(&after).condition, Condition::Unknown);
    assert!(after.restored(&anchor()));
    let again = after.raise(raised(anchor(), Priority::Alarm), secs(105));
    assert_eq!(again, id);
    assert_eq!(one(&after).condition, Condition::Active);
    assert!(!after.restored(&anchor()));
}

// Criteria 1 and 2.
#[test]
fn an_ended_alert_stays_ended() {
    let mut before = Alerts::default();
    before.raise(raised(anchor(), Priority::Alarm), secs(1));
    before.end(&anchor(), secs(2));
    let after = restart(&before, 100);
    assert_eq!(one(&after).condition, Condition::Ended);
    assert_eq!(one(&after).ended, Some(secs(2)));
    assert!(!after.restored(&anchor()));
}

// Criterion 3.
#[test]
fn a_man_overboard_raised_by_hand_is_active_as_before() {
    let mut beacons = crate::beacons::Beacons::default();
    let mut before = Alerts::default();
    beacons.press(None, "crew", &mut before, secs(1)).unwrap();
    let mut after = restart(&before, 100);
    assert_eq!(one(&after), one(&before));
    assert!(after.drain_transitions().is_empty());
}

// Criterion 4.
#[test]
fn a_silence_is_not_restored() {
    let mut before = Alerts::default();
    let id = before
        .raise(raised(anchor(), Priority::Alarm), secs(1))
        .unwrap();
    before.silence(id, "crew", secs(2)).unwrap();
    assert!(one(&before).silence.is_some());
    assert!(one(&restart(&before, 3)).silence.is_none());
}

// Criterion 5.
#[test]
fn the_wait_before_an_escalation_starts_again_at_the_restart() {
    let mut before = Alerts::default();
    before.raise(raised(anchor(), Priority::Warning), secs(0));
    let mut after = restart(&before, 1000);
    after.tick(secs(1000 + ESCALATE_AFTER.as_secs() - 1));
    assert_eq!(one(&after).priority, Priority::Warning);
    after.tick(secs(1000 + ESCALATE_AFTER.as_secs()));
    assert_eq!(one(&after).priority, Priority::Alarm);
}

// Criterion 5.
#[test]
fn an_escalation_that_had_happened_holds() {
    let mut before = Alerts::default();
    before.raise(raised(anchor(), Priority::Warning), secs(0));
    before.tick(secs(ESCALATE_AFTER.as_secs()));
    let mut after = restart(&before, 1000);
    assert_eq!(one(&after).priority, Priority::Alarm);
    // The producer says it again as the warning that it gave.
    after.raise(raised(anchor(), Priority::Warning), secs(1001));
    assert_eq!(one(&after).priority, Priority::Alarm);
}
