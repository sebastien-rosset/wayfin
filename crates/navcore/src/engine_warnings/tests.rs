//! Tests for SPEC-0112, criteria 1 to 6.

use engine_api::{Alert, Change, Condition, Fault, Monotonic, Origin, Priority, Subject};

use super::*;
use crate::alerts::Alerts;

fn secs(seconds: u64) -> Monotonic {
    Monotonic::from_secs(seconds)
}

fn engine(instance: u8, first: u16, second: u16) -> StatusReport {
    StatusReport {
        part: EnginePart::Engine,
        instance,
        words: [Some(first), Some(second)],
    }
}

fn gearbox(instance: u8, word: u16) -> StatusReport {
    StatusReport {
        part: EnginePart::Transmission,
        instance,
        words: [Some(word), None],
    }
}

fn list(alerts: &Alerts) -> Vec<Alert> {
    alerts.cell().load().to_vec()
}

fn kinds(alerts: &Alerts) -> Vec<(String, Priority)> {
    list(alerts)
        .iter()
        .map(|a| (a.identity.kind.to_string(), a.priority))
        .collect()
}

fn said(reports: &[StatusReport]) -> Alerts {
    let mut warnings = EngineWarnings::default();
    let mut alerts = Alerts::default();
    for report in reports {
        warnings.report("a", *report, &mut alerts, secs(1));
    }
    alerts
}

// Criteria 1 and 3: the table.
#[test]
fn each_bit_has_its_kind_and_priority_and_some_raise_nothing() {
    use Priority::{Alarm, Warning};
    let expected = [
        ("check-engine", Alarm),
        ("over-temperature", Alarm),
        ("low-oil-pressure", Alarm),
        ("low-oil-level", Alarm),
        ("low-fuel-pressure", Alarm),
        ("low-system-voltage", Warning),
        ("low-coolant-level", Alarm),
        ("water-flow", Alarm),
        ("water-in-fuel", Warning),
        ("charge-indicator", Alarm),
        ("high-boost-pressure", Warning),
        ("rev-limit-exceeded", Warning),
        ("egr-system", Warning),
        ("throttle-position-sensor", Warning),
        ("emergency-stop", Alarm),
        ("warning-level-1", Warning),
        ("warning-level-2", Warning),
        ("power-reduction", Warning),
        ("communication-error", Warning),
        ("shutting-down", Alarm),
    ];
    // All 16 bits set is how a word that is not given reads, so one bit is left out.
    let alerts = said(&[engine(0, 0xFFFE, 0x00FF), engine(0, 0x0001, 0x00FF)]);
    let mut got = kinds(&alerts);
    got.sort();
    let mut want: Vec<(String, Priority)> = expected
        .iter()
        .map(|(kind, priority)| (format!("engine.{kind}"), *priority))
        .collect();
    want.sort();
    assert_eq!(got, want);

    let alerts = said(&[gearbox(1, 0x1F)]);
    assert_eq!(
        kinds(&alerts),
        [
            ("transmission.check".to_owned(), Warning),
            ("transmission.over-temperature".to_owned(), Alarm),
            ("transmission.low-oil-pressure".to_owned(), Alarm),
            ("transmission.low-oil-level".to_owned(), Alarm),
            ("transmission.sail-drive".to_owned(), Warning),
        ]
    );
    let alarm = &list(&alerts)[1];
    assert_eq!(alarm.identity.subject, Subject::Instance("engine1".into()));
    assert_eq!(
        alarm.identity.origin,
        Origin::Device {
            source: "a".into(),
            id: 1
        }
    );
}

// Criterion 2.
#[test]
fn the_same_again_is_nothing_new_and_a_cleared_bit_ends_only_its_own() {
    let mut warnings = EngineWarnings::default();
    let mut alerts = Alerts::default();
    warnings.report("a", engine(0, 0b110, 0), &mut alerts, secs(1));
    warnings.report("a", engine(0, 0b110, 0), &mut alerts, secs(2));
    let changes: Vec<Change> = alerts
        .drain_transitions()
        .iter()
        .map(|t| t.change)
        .collect();
    assert_eq!(changes, [Change::Raised, Change::Raised]);
    warnings.report("a", engine(0, 0b100, 0), &mut alerts, secs(3));
    let conditions: Vec<Condition> = list(&alerts).iter().map(|a| a.condition).collect();
    assert_eq!(conditions, [Condition::Ended, Condition::Active]);
}

// Criterion 4.
#[test]
fn a_silent_device_leaves_its_warnings_unknown_until_it_is_heard() {
    let mut warnings = EngineWarnings::default();
    let mut alerts = Alerts::default();
    warnings.report("a", engine(0, 0b10, 0), &mut alerts, secs(1));
    warnings.report("b", engine(0, 0b10, 0), &mut alerts, secs(20));
    warnings.tick(&mut alerts, secs(30));
    assert!(
        list(&alerts)
            .iter()
            .all(|a| a.condition == Condition::Active)
    );
    warnings.tick(&mut alerts, secs(31));
    let conditions: Vec<Condition> = list(&alerts).iter().map(|a| a.condition).collect();
    assert_eq!(conditions, [Condition::Unknown, Condition::Active]);
    warnings.report("a", engine(0, 0b10, 0), &mut alerts, secs(40));
    assert_eq!(list(&alerts)[0].condition, Condition::Active);
}

// Criterion 5.
#[test]
fn engines_devices_and_parts_are_apart() {
    let alerts = said(&[engine(0, 2, 0), engine(1, 2, 0), gearbox(0, 2)]);
    assert_eq!(list(&alerts).len(), 3);
    let mut warnings = EngineWarnings::default();
    let mut alerts = Alerts::default();
    warnings.report("a", engine(0, 2, 0), &mut alerts, secs(1));
    warnings.report("b", engine(0, 2, 0), &mut alerts, secs(1));
    warnings.report("b", engine(0, 0, 0), &mut alerts, secs(2));
    let conditions: Vec<Condition> = list(&alerts).iter().map(|a| a.condition).collect();
    assert_eq!(conditions, [Condition::Active, Condition::Ended]);
}

// Criterion 6.
#[test]
fn a_word_that_is_not_given_changes_nothing() {
    let mut warnings = EngineWarnings::default();
    let mut alerts = Alerts::default();
    warnings.report("a", engine(0, 2, 1), &mut alerts, secs(1));
    for words in [[None, None], [Some(0xFFFF), Some(0xFFFF)]] {
        let report = StatusReport {
            words,
            ..engine(0, 0, 0)
        };
        warnings.report("a", report, &mut alerts, secs(2));
    }
    assert_eq!(list(&alerts).len(), 2);
    assert!(
        list(&alerts)
            .iter()
            .all(|a| a.condition == Condition::Active)
    );
}

#[test]
fn a_device_with_nothing_raised_makes_room_before_one_with_an_alarm() {
    let mut warnings = EngineWarnings::default();
    let mut alerts = Alerts::default();
    warnings.report("first", engine(0, 2, 0), &mut alerts, secs(1));
    for n in 0..MAX_FOLLOWED {
        warnings.report(&format!("d{n}"), engine(0, 0, 0), &mut alerts, secs(2));
    }
    assert_eq!(list(&alerts)[0].condition, Condition::Active);
}

// The devices followed are bounded, and what one that is dropped said is not left as current.
#[test]
fn the_device_heard_longest_ago_makes_room_and_its_warnings_are_unknown() {
    let mut warnings = EngineWarnings::default();
    let mut alerts = Alerts::default();
    warnings.report("first", engine(0, 2, 0), &mut alerts, secs(1));
    for n in 0..MAX_FOLLOWED {
        warnings.report(&format!("d{n}"), engine(0, 2, 0), &mut alerts, secs(2));
    }
    assert_eq!(list(&alerts)[0].condition, Condition::Unknown);
}

fn conditions(alerts: &Alerts) -> Vec<Condition> {
    list(alerts).iter().map(|a| a.condition).collect()
}

// Criterion 4: a word that is no longer given is silence about what it said.
#[test]
fn a_word_that_stops_being_given_leaves_its_alerts_unknown() {
    let mut warnings = EngineWarnings::default();
    let mut alerts = Alerts::default();
    warnings.report("a", engine(0, 2, 0x80), &mut alerts, secs(1));
    let only_first = StatusReport {
        words: [Some(2), None],
        ..engine(0, 0, 0)
    };
    for t in 2..=31 {
        warnings.report("a", only_first, &mut alerts, secs(t));
        warnings.tick(&mut alerts, secs(t));
    }
    assert_eq!(conditions(&alerts), [Condition::Active, Condition::Unknown]);
}

// Criterion 10.
#[test]
fn a_renamed_device_leaves_nothing_behind_once_its_successor_speaks() {
    let mut warnings = EngineWarnings::default();
    let mut alerts = Alerts::default();
    let old = "nmea2000:c:5";
    warnings.report(old, engine(0, 2, 0), &mut alerts, secs(1));
    warnings.report("nmea2000:c:50", engine(1, 2, 0), &mut alerts, secs(1));
    let prefixes = [format!("{old}:"), format!("{old}.")];
    warnings.withdraw(&prefixes, &mut alerts, secs(2));
    assert_eq!(conditions(&alerts), [Condition::Unknown, Condition::Active]);
    // Another part, instance or connection does not speak for it.
    warnings.report("nmea2000:c:n1", gearbox(0, 0), &mut alerts, secs(3));
    warnings.report("nmea2000:c:n1", engine(1, 0, 0), &mut alerts, secs(3));
    warnings.report("nmea2000:d:n1", engine(0, 0, 0), &mut alerts, secs(3));
    assert_eq!(conditions(&alerts)[0], Condition::Unknown);
    warnings.report("nmea2000:c:n1", engine(0, 2, 0), &mut alerts, secs(4));
    assert_eq!(
        conditions(&alerts),
        [Condition::Ended, Condition::Active, Condition::Active]
    );
}

#[test]
fn a_successor_that_gives_one_word_speaks_for_that_word_only() {
    let mut warnings = EngineWarnings::default();
    let mut alerts = Alerts::default();
    warnings.report("nmea2000:c:5", engine(0, 2, 0x80), &mut alerts, secs(1));
    warnings.withdraw(&["nmea2000:c:5:".to_owned()], &mut alerts, secs(2));
    let only_first = StatusReport {
        words: [Some(0), None],
        ..engine(0, 0, 0)
    };
    warnings.report("nmea2000:c:n1", only_first, &mut alerts, secs(3));
    assert_eq!(conditions(&alerts), [Condition::Ended, Condition::Unknown]);
}

// Criterion 11.
#[test]
fn a_device_that_was_dropped_still_ends_what_it_clears() {
    let mut warnings = EngineWarnings::default();
    let mut alerts = Alerts::default();
    warnings.report("first", engine(0, 2, 0), &mut alerts, secs(1));
    for n in 0..MAX_FOLLOWED {
        warnings.report(&format!("d{n}"), engine(0, 2, 0), &mut alerts, secs(2));
    }
    assert_eq!(conditions(&alerts)[0], Condition::Unknown);
    warnings.report("first", engine(0, 0, 0), &mut alerts, secs(3));
    assert_eq!(conditions(&alerts)[0], Condition::Ended);
}

fn codes(listed: &[u32]) -> FaultReport {
    FaultReport {
        part: EnginePart::Engine,
        instance: 0,
        priority: Priority::Warning,
        faults: listed
            .iter()
            .map(|&code| Fault {
                code,
                text: format!("code {code}"),
            })
            .collect(),
    }
}

fn texts(alerts: &Alerts) -> Vec<(String, Condition)> {
    list(alerts)
        .iter()
        .map(|a| {
            let text = a.details.text.clone().unwrap_or_default();
            (text, a.condition)
        })
        .collect()
}

// SPEC-0193, criteria 3 to 5.
#[test]
fn each_fault_code_is_an_alert_until_it_is_no_longer_listed() {
    use Condition::{Active, Ended};
    let mut warnings = EngineWarnings::default();
    let mut alerts = Alerts::default();
    warnings.faults("nmea2000:a:0", &codes(&[1, 2]), &mut alerts, secs(1));
    warnings.faults("nmea2000:a:0", &codes(&[1, 2]), &mut alerts, secs(2));
    let raised = list(&alerts);
    assert_eq!(raised.len(), 2);
    assert_eq!(raised[0].identity.kind.as_ref(), "engine.fault");
    assert_eq!(raised[0].priority, Priority::Warning);
    warnings.faults("nmea2000:a:0", &codes(&[2]), &mut alerts, secs(3));
    assert_eq!(
        texts(&alerts),
        [("code 1".to_owned(), Ended), ("code 2".to_owned(), Active)]
    );
    warnings.faults("nmea2000:a:0", &codes(&[]), &mut alerts, secs(4));
    assert!(list(&alerts).iter().all(|a| a.condition == Ended));
}

// SPEC-0193, criterion 6.
#[test]
fn silence_and_a_new_name_leave_codes_unknown() {
    let mut warnings = EngineWarnings::default();
    let mut alerts = Alerts::default();
    warnings.faults("nmea2000:a:0", &codes(&[1]), &mut alerts, secs(1));
    warnings.tick(&mut alerts, secs(30));
    assert_eq!(list(&alerts)[0].condition, Condition::Active);
    warnings.tick(&mut alerts, secs(31));
    assert_eq!(list(&alerts)[0].condition, Condition::Unknown);
    warnings.faults("nmea2000:a:0", &codes(&[1]), &mut alerts, secs(32));
    warnings.withdraw(&["nmea2000:a:0:".to_owned()], &mut alerts, secs(33));
    assert_eq!(list(&alerts)[0].condition, Condition::Unknown);
    // Its successor lists nothing: the old codes are over.
    warnings.faults("nmea2000:a:abc", &codes(&[]), &mut alerts, secs(34));
    assert_eq!(list(&alerts)[0].condition, Condition::Ended);
}

// SPEC-0193, criterion 3.
#[test]
fn a_red_lamp_raises_the_priority_of_a_live_code() {
    let mut warnings = EngineWarnings::default();
    let mut alerts = Alerts::default();
    warnings.faults("a", &codes(&[1]), &mut alerts, secs(1));
    let red = FaultReport {
        priority: Priority::Alarm,
        ..codes(&[1])
    };
    warnings.faults("a", &red, &mut alerts, secs(2));
    assert_eq!(
        kinds(&alerts),
        [("engine.fault".to_owned(), Priority::Alarm)]
    );
}

// SPEC-0193, criteria 4 and 5: the engine that a device's codes are of can change while it runs.
#[test]
fn codes_that_move_to_another_engine_leave_none_behind() {
    use Condition::{Active, Ended};
    let other = |listed: &[u32]| FaultReport {
        instance: 1,
        ..codes(listed)
    };
    let mut warnings = EngineWarnings::default();
    let mut alerts = Alerts::default();
    warnings.faults("nmea2000:a:0", &codes(&[1]), &mut alerts, secs(1));
    warnings.faults("nmea2000:a:0", &other(&[1]), &mut alerts, secs(2));
    assert_eq!(
        texts(&alerts),
        [("code 1".to_owned(), Ended), ("code 1".to_owned(), Active)]
    );
    warnings.faults("nmea2000:a:0", &other(&[]), &mut alerts, secs(3));
    assert!(list(&alerts).iter().all(|a| a.condition == Ended));
}

// SPEC-0193, criterion 4: a list speaks only for its own device and part.
#[test]
fn a_list_leaves_other_devices_and_parts_alone() {
    let of = |part, instance| FaultReport {
        part,
        instance,
        ..codes(&[1])
    };
    let mut warnings = EngineWarnings::default();
    let mut alerts = Alerts::default();
    let engine = of(EnginePart::Engine, 0);
    warnings.faults("nmea2000:a:0", &engine, &mut alerts, secs(1));
    // Another device, and another part of the first, of another engine.
    let second = of(EnginePart::Engine, 1);
    warnings.faults("nmea2000:a:1", &second, &mut alerts, secs(2));
    let gearbox = of(EnginePart::Transmission, 1);
    warnings.faults("nmea2000:a:0", &gearbox, &mut alerts, secs(3));
    assert_eq!(list(&alerts).len(), 3);
    assert!(
        list(&alerts)
            .iter()
            .all(|a| a.condition == Condition::Active)
    );
}
