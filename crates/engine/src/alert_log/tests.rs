#![allow(clippy::unwrap_used)]

use engine_api::{
    Alert, AlertId, Change, Condition, Details, Identity, Monotonic, Origin, Priority, Subject,
};

use super::*;

fn entry(change: Change, value: f64, priority: Priority) -> Entry {
    Entry {
        time: 0,
        change,
        alert: Alert {
            id: AlertId(1),
            identity: Identity {
                kind: "limit".into(),
                subject: Subject::Instance("shallow".into()),
                origin: Origin::Engine("limits".into()),
            },
            priority,
            condition: Condition::Active,
            details: Details {
                values: vec![("value".into(), value)],
                ..Details::default()
            },
            raised: Monotonic::ZERO,
            changed: Monotonic::ZERO,
            ended: None,
            acknowledged: None,
            silence: None,
            escalated: None,
        },
    }
}

// SPEC-0214, criterion 13.
#[test]
fn a_change_of_values_alone_is_no_history() {
    let mut kept = Kept::default();
    let mut takes = |change, value, priority| kept.takes(&entry(change, value, priority));
    assert!(takes(Change::Raised, 2.0, Priority::Warning));
    assert!(!takes(Change::Updated, 1.9, Priority::Warning));
    assert!(!takes(Change::Updated, 1.8, Priority::Warning));
    assert!(takes(Change::Updated, 1.8, Priority::Caution));
    assert!(takes(Change::Silenced, 1.8, Priority::Caution));
    assert!(takes(Change::Removed, 1.8, Priority::Caution));
    // Nothing is remembered of one that is gone.
    assert!(takes(Change::Updated, 1.8, Priority::Caution));
    // A call that says something new is not a value that moved.
    let mut called = entry(Change::Updated, 1.8, Priority::Caution);
    called.alert.details.call = Some(Box::default());
    assert!(kept.takes(&called));
}
