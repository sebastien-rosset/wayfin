#![allow(clippy::unwrap_used, clippy::expect_used)]

use engine_api::{Alert, Condition, Subject};

use super::*;

const DEPTH: &str = "environment.depth.belowKeel";

fn secs(seconds: u64) -> Monotonic {
    Monotonic::from_millis(seconds * 1000)
}

/// An alarm for under 3 m after 5 s, ended half a metre over it.
fn shallow() -> Limit {
    Limit {
        name: "shallow".to_owned(),
        path: DEPTH.to_owned(),
        bound: Bound::Below(3.0),
        priority: Priority::Alarm,
        delay: Duration::from_secs(5),
        margin: 0.5,
        magnitude: false,
    }
}

struct Watch {
    monitor: Monitor,
    alerts: Alerts,
}

impl Watch {
    fn new(limit: Limit) -> Self {
        let mut watch = Self {
            monitor: Monitor::default(),
            alerts: Alerts::default(),
        };
        watch.monitor.set(&[limit], &mut watch.alerts, secs(0));
        watch
    }

    fn at(&mut self, seconds: u64, value: Option<f64>) {
        let sample = value.map_or(Sample::Nothing, Sample::Fresh);
        self.monitor
            .step(|_| sample, &mut self.alerts, secs(seconds));
    }

    /// The same value every second.
    fn during(&mut self, from: u64, to: u64, value: Option<f64>) {
        for t in from..=to {
            self.at(t, value);
        }
    }

    fn of(&self, kind: &str) -> Option<Alert> {
        let list = self.alerts.cell().load();
        list.iter().find(|a| a.identity.kind == kind).cloned()
    }

    fn live(&self) -> Vec<(String, Condition)> {
        let list = self.alerts.cell().load();
        list.iter()
            .filter(|a| a.condition != Condition::Ended)
            .map(|a| (a.identity.kind.to_string(), a.condition))
            .collect()
    }
}

fn active(kind: &str) -> (String, Condition) {
    (kind.to_owned(), Condition::Active)
}

// Criterion 1.
#[test]
fn a_depth_under_the_limit_for_the_delay_is_one_alert_with_both_values() {
    let mut watch = Watch::new(shallow());
    watch.during(1, 5, Some(2.0));
    assert_eq!(watch.live(), []);
    watch.during(6, 20, Some(2.0));
    assert_eq!(watch.live(), [active(LIMIT)]);
    let alert = watch.of(LIMIT).unwrap();
    assert_eq!(alert.priority, Priority::Alarm);
    assert_eq!(alert.identity.subject, Subject::Instance("shallow".into()));
    assert_eq!(alert.identity.origin, ORIGIN);
    assert_eq!(
        alert.details.values,
        [("value".into(), 2.0), ("limit".into(), 3.0)]
    );
}

// Criterion 2.
#[test]
fn flapping_faster_than_the_delay_is_nothing() {
    let mut watch = Watch::new(shallow());
    for t in 1..60 {
        watch.at(t, Some(if t % 3 == 0 { 3.1 } else { 2.9 }));
    }
    assert_eq!(watch.live(), []);
}

#[test]
fn within_the_margin_a_live_alert_stays_and_past_it_ends_after_the_delay() {
    let mut watch = Watch::new(shallow());
    watch.during(1, 6, Some(2.0));
    for t in 7..40 {
        watch.at(t, Some(if t % 2 == 0 { 2.9 } else { 3.4 }));
    }
    assert_eq!(watch.live(), [active(LIMIT)]);
    watch.during(40, 44, Some(3.5));
    assert_eq!(watch.live(), [active(LIMIT)]);
    watch.at(45, Some(3.5));
    assert_eq!(watch.live(), []);
}

// Criterion 3.
#[test]
fn a_stale_value_leaves_the_alert_unknown_and_the_watch_blind() {
    let mut watch = Watch::new(shallow());
    watch.during(1, 6, Some(2.0));
    watch.during(7, 35, None);
    assert_eq!(watch.live(), [(LIMIT.to_owned(), Condition::Unknown)]);
    watch.at(36, None);
    let blind = watch.of(BLIND).expect("told");
    assert_eq!(blind.priority, Priority::Warning);
    watch.at(37, Some(2.0));
    assert_eq!(watch.live(), [active(LIMIT)]);
}

// Criterion 4.
#[test]
fn a_path_that_never_gets_a_value_is_told_after_30_s() {
    let mut watch = Watch::new(Limit {
        priority: Priority::Caution,
        ..shallow()
    });
    watch.during(1, 29, None);
    assert_eq!(watch.live(), []);
    watch.at(30, None);
    assert_eq!(watch.of(BLIND).unwrap().priority, Priority::Caution);
}

// Criterion 5.
#[test]
fn values_that_come_and_go_all_past_the_limit_raise() {
    let mut watch = Watch::new(shallow());
    for t in 1..20 {
        watch.at(t, (t % 4 == 1).then_some(2.0));
    }
    assert!(watch.of(LIMIT).is_some());
}

#[test]
fn a_long_gap_starts_the_delay_again() {
    let mut watch = Watch::new(shallow());
    watch.during(1, 3, Some(2.0));
    watch.during(4, 40, None);
    watch.during(41, 45, Some(2.0));
    assert!(watch.of(LIMIT).is_none());
}

// Criterion 6.
#[test]
fn a_limit_removed_ends_and_one_changed_is_assessed_at_once() {
    let mut watch = Watch::new(shallow());
    watch.during(1, 6, Some(2.0));
    let lower = Limit {
        bound: Bound::Below(1.5),
        ..shallow()
    };
    watch.monitor.set(&[lower], &mut watch.alerts, secs(7));
    watch.at(7, Some(2.0));
    assert_eq!(watch.live(), []);
    watch.monitor.set(&[shallow()], &mut watch.alerts, secs(8));
    watch.at(8, Some(2.0));
    assert_eq!(watch.live(), [active(LIMIT)]);
    watch.monitor.set(&[], &mut watch.alerts, secs(9));
    assert_eq!(watch.live(), []);
    watch.during(10, 60, None);
    assert_eq!(watch.live(), []);
}

#[test]
fn above_is_past_upwards() {
    let mut watch = Watch::new(Limit {
        bound: Bound::Above(10.0),
        delay: Duration::ZERO,
        ..shallow()
    });
    watch.at(1, Some(10.0));
    assert_eq!(watch.live(), []);
    watch.at(2, Some(10.1));
    assert_eq!(watch.live(), [active(LIMIT)]);
}

// Criterion 8.
#[test]
fn with_magnitude_an_error_to_either_side_raises() {
    for value in [-60.0, 60.0] {
        let mut watch = Watch::new(Limit {
            bound: Bound::Above(50.0),
            delay: Duration::ZERO,
            magnitude: true,
            ..shallow()
        });
        watch.at(1, Some(value));
        assert_eq!(watch.live(), [active(LIMIT)], "{value}");
    }
}

#[test]
fn a_path_with_no_number_is_named_once_and_is_blind() {
    let mut watch = Watch::new(shallow());
    let mut named = Vec::new();
    for t in 1..=30 {
        named.extend(
            watch
                .monitor
                .step(|_| Sample::NotANumber, &mut watch.alerts, secs(t)),
        );
    }
    assert_eq!(named, ["shallow"]);
    assert!(watch.of(BLIND).is_some());
}

#[test]
fn a_change_that_leaves_the_numbers_alone_ends_nothing() {
    let mut watch = Watch::new(shallow());
    watch.during(1, 6, Some(2.0));
    watch.at(7, Some(3.2));
    let quieter = Limit {
        priority: Priority::Warning,
        margin: 1.0,
        ..shallow()
    };
    watch.monitor.set(&[quieter], &mut watch.alerts, secs(8));
    watch.at(8, Some(3.2));
    assert_eq!(watch.live(), [active(LIMIT)]);
}

#[test]
fn time_with_no_value_does_not_count_towards_the_end() {
    let mut watch = Watch::new(shallow());
    watch.during(1, 6, Some(2.0));
    watch.at(7, Some(9.0));
    watch.during(8, 30, None);
    watch.at(31, Some(9.0));
    assert_eq!(watch.live(), [active(LIMIT)]);
}

#[test]
fn what_cannot_be_read_is_told_as_not_watched_until_it_can() {
    let mut watch = Watch::new(shallow());
    let broken = ["deep".to_owned()];
    watch
        .monitor
        .unreadable(&broken, true, &mut watch.alerts, secs(1));
    assert_eq!(watch.live(), [active(BLIND), active(BLIND)]);
    watch
        .monitor
        .unreadable(&[], false, &mut watch.alerts, secs(2));
    assert_eq!(watch.live(), []);
}
