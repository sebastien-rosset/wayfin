#![allow(clippy::unwrap_used)]

use engine_api::{Alert, Condition, Priority, Subject};

use super::*;

const SET: u32 = 211_000_001;
const OTHER: u32 = 244_000_002;

fn secs(seconds: u64) -> Monotonic {
    Monotonic::from_millis(seconds * 1000)
}

#[derive(Default)]
struct Watch {
    check: Check,
    alerts: Alerts,
}

impl Watch {
    fn set() -> Self {
        let mut watch = Self::default();
        watch.check.set(Some(SET));
        watch
    }

    fn hear(&mut self, source: &str, mmsi: u32, at: u64) {
        self.check.said(&SourceId::new(source), mmsi, secs(at));
        self.check.step(&mut self.alerts, secs(at));
    }

    fn tick(&mut self, at: u64) {
        self.check.step(&mut self.alerts, secs(at));
    }

    fn list(&self) -> Vec<Alert> {
        self.alerts.cell().load().to_vec()
    }

    fn condition(&self) -> Option<Condition> {
        let list = self.list();
        list.first().map(|alert| alert.condition)
    }
}

// Criterion 1.
#[test]
fn another_number_is_one_warning_with_both() {
    let mut watch = Watch::set();
    for t in 1..10 {
        watch.hear("ais", OTHER, t);
    }
    let list = watch.list();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].identity.kind, KIND);
    assert_eq!(list[0].identity.subject, Subject::OwnVessel);
    assert_eq!(list[0].identity.origin, ORIGIN);
    assert_eq!(list[0].priority, Priority::Warning);
    assert_eq!(
        list[0].details.values,
        [
            ("set".into(), f64::from(SET)),
            ("sent".into(), f64::from(OTHER))
        ]
    );
    assert_eq!(watch.alerts.drain_transitions().len(), 1);
}

// Criterion 3.
#[test]
fn the_set_number_ends_it() {
    let mut watch = Watch::set();
    watch.hear("ais", OTHER, 1);
    watch.hear("ais", SET, 2);
    assert_eq!(watch.condition(), Some(Condition::Ended));
}

#[test]
fn a_changed_or_removed_setting_that_agrees_ends_it() {
    for set in [Some(OTHER), None] {
        let mut watch = Watch::set();
        watch.hear("ais", OTHER, 1);
        watch.check.set(set);
        watch.tick(2);
        assert_eq!(watch.condition(), Some(Condition::Ended), "{set:?}");
    }
}

// Criterion 4.
#[test]
fn with_no_number_set_or_an_equal_one_there_is_nothing() {
    let mut watch = Watch::default();
    watch.hear("ais", OTHER, 1);
    let mut equal = Watch::set();
    equal.hear("ais", SET, 1);
    assert_eq!((watch.list().len(), equal.list().len()), (0, 0));
}

// Criterion 5.
#[test]
fn twenty_minutes_of_silence_is_unknown() {
    let mut watch = Watch::set();
    watch.hear("ais", OTHER, 1);
    watch.tick(1201);
    assert_eq!(watch.condition(), Some(Condition::Active));
    watch.tick(1202);
    assert_eq!(watch.condition(), Some(Condition::Unknown));
    watch.hear("ais", OTHER, 1300);
    assert_eq!(watch.condition(), Some(Condition::Active));
}

// Criterion 6, also when the other one then goes silent.
#[test]
fn one_that_agrees_does_not_end_what_another_says() {
    let mut watch = Watch::set();
    watch.hear("a", OTHER, 1);
    watch.hear("b", SET, 2);
    assert_eq!(watch.condition(), Some(Condition::Active));
    watch.hear("b", SET, 2000);
    assert_eq!(watch.condition(), Some(Condition::Unknown));
}

#[test]
fn a_connection_that_is_taken_away_ends_what_it_said() {
    let mut watch = Watch::set();
    watch.hear("nmea0183:a:VDO", OTHER, 1);
    watch.check.withdraw(&["nmea0183:a:".to_owned()]);
    watch.tick(2);
    assert_eq!(watch.condition(), Some(Condition::Ended));
}

// Criterion 7.
#[test]
fn no_number_and_a_beacon_are_ignored() {
    let mut watch = Watch::set();
    watch.hear("ais", 0, 1);
    watch.hear("ais", 970_000_001, 2);
    assert_eq!(watch.list().len(), 0);
}

#[test]
fn a_full_memory_forgets_one_that_agrees_before_one_that_does_not() {
    let mut watch = Watch::set();
    watch.hear("odd", OTHER, 1);
    for n in 0..MAX_HEARD {
        watch.hear(&format!("s{n}"), SET, 2);
    }
    assert_eq!(watch.condition(), Some(Condition::Active));
}

#[test]
fn when_none_agrees_the_one_heard_longest_ago_is_forgotten() {
    let mut watch = Watch::set();
    watch.hear("oldest", OTHER, 1);
    for n in 0..MAX_HEARD {
        watch.hear(&format!("s{n}"), OTHER, 2);
    }
    watch.check.withdraw(&["s".to_owned()]);
    watch.tick(3);
    assert_eq!(watch.condition(), Some(Condition::Ended));
}
