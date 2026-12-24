//! Tests for SPEC-0101: what is due.

use proptest::prelude::*;

use super::*;
use crate::alerts::{Alerts, Raise};
use engine_api::{Details, Identity, Origin, Subject};

fn secs(seconds: u64) -> Monotonic {
    Monotonic::from_secs(seconds)
}

fn condition(number: u32, priority: Priority) -> Raise {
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

fn rule(id: &str) -> Rule {
    Rule {
        id: id.to_owned(),
        label: id.to_owned(),
        enabled: true,
        priorities: None,
        kinds: None,
        subjects: None,
        on: default_on(),
        action: Action::Sound,
        repeat: None,
    }
}

struct Boat {
    alerts: Alerts,
    actions: Actions,
}

impl Boat {
    fn with(rules: Vec<Rule>) -> Self {
        let mut actions = Actions::default();
        actions.set_rules(rules);
        Self {
            alerts: Alerts::default(),
            actions,
        }
    }

    /// The ids of the rules that are due at this time, in order.
    fn due(&mut self, at: u64) -> Vec<String> {
        self.alerts.tick(secs(at));
        let transitions = self.alerts.drain_transitions();
        let list = self.alerts.cell().load();
        self.actions
            .observe(&transitions, &list, secs(at))
            .into_iter()
            .map(|due| due.rule)
            .collect()
    }

    fn raise(&mut self, priority: Priority, at: u64) -> AlertId {
        self.alerts
            .raise(condition(1, priority), secs(at))
            .expect("room")
    }

    fn undelivered(&self) -> bool {
        self.actions.undelivered(&self.alerts.cell().load())
    }
}

const NONE: [&str; 0] = [];

// Criterion 2.
#[test]
fn a_rule_is_due_once_for_what_it_matches() {
    let matching = |change: fn(&mut Rule)| {
        let mut r = rule("r");
        change(&mut r);
        let mut boat = Boat::with(vec![r]);
        boat.raise(Priority::Alarm, 1);
        let first = boat.due(1);
        assert_eq!(boat.due(100), NONE);
        first.len()
    };
    assert_eq!(matching(|_| {}), 1);
    assert_eq!(matching(|r| r.enabled = false), 0);
    assert_eq!(matching(|r| r.priorities = Some(vec![Priority::Alarm])), 1);
    assert_eq!(
        matching(|r| r.priorities = Some(vec![Priority::Warning])),
        0
    );
    assert_eq!(matching(|r| r.kinds = Some(vec!["test.".to_owned()])), 1);
    assert_eq!(
        matching(|r| r.kinds = Some(vec!["test.condition".to_owned()])),
        1
    );
    assert_eq!(matching(|r| r.kinds = Some(vec!["test".to_owned()])), 0);
    assert_eq!(
        matching(|r| r.subjects = Some(vec![SubjectKind::Target])),
        1
    );
    assert_eq!(
        matching(|r| r.subjects = Some(vec![SubjectKind::Source])),
        0
    );
    assert_eq!(matching(|r| r.on = vec![Change::Ended]), 0);
}

#[test]
fn a_rule_can_run_when_an_alert_is_acknowledged_or_removed() {
    let mut r = rule("off");
    r.on = vec![Change::Acknowledged, Change::Removed];
    let mut boat = Boat::with(vec![r]);
    let id = boat.raise(Priority::Alarm, 1);
    assert_eq!(boat.due(1), NONE);
    boat.alerts
        .acknowledge(id, "crew", secs(2))
        .expect("acknowledged");
    assert_eq!(boat.due(2), ["off"]);
    boat.alerts
        .end(&condition(1, Priority::Alarm).identity, secs(3));
    assert_eq!(boat.due(3), ["off"]);
}

fn repeating(every: u64) -> Rule {
    Rule {
        repeat: Some(Duration::from_secs(every)),
        ..rule("r")
    }
}

// Criterion 3.
#[test]
fn a_repeat_stops_when_the_alert_is_taken_silenced_or_over() {
    let mut boat = Boat::with(vec![repeating(5)]);
    let id = boat.raise(Priority::Alarm, 1);
    assert_eq!(boat.due(1), ["r"]);
    assert_eq!(boat.due(5), NONE);
    assert_eq!(boat.due(6), ["r"]);
    boat.alerts.silence(id, "crew", secs(7)).expect("silenced");
    assert_eq!(boat.due(12), NONE);
    assert_eq!(boat.due(36), NONE);
    assert_eq!(boat.due(37), ["r"]);
    assert_eq!(boat.due(38), NONE);
    boat.alerts
        .acknowledge(id, "crew", secs(40))
        .expect("acknowledged");
    assert_eq!(boat.due(100), NONE);

    let mut boat = Boat::with(vec![repeating(5)]);
    boat.raise(Priority::Alarm, 1);
    boat.due(1);
    boat.alerts
        .unknown(&condition(1, Priority::Alarm).identity, secs(2));
    assert_eq!(boat.due(6), ["r"]);
    boat.alerts
        .end(&condition(1, Priority::Alarm).identity, secs(7));
    assert_eq!(boat.due(100), NONE);
}

// Criterion 3: a long interval does not delay the sound after a silence.
#[test]
fn a_rule_that_does_not_run_on_silence_ended_resumes_at_once() {
    let mut r = repeating(600);
    r.on = vec![Change::Raised];
    let mut boat = Boat::with(vec![r]);
    let id = boat.raise(Priority::Alarm, 1);
    boat.due(1);
    boat.alerts.silence(id, "crew", secs(2)).expect("silenced");
    assert_eq!(boat.due(2), NONE);
    assert_eq!(boat.due(32), ["r"]);
}

// Criterion 10.
#[test]
fn a_repeat_covers_an_alert_it_was_not_told_about() {
    // A rule that is added while the alert is there.
    let mut boat = Boat::with(Vec::new());
    boat.raise(Priority::Alarm, 1);
    assert_eq!(boat.due(1), NONE);
    boat.actions.set_rules(vec![repeating(5)]);
    assert_eq!(boat.due(2), ["r"]);
    assert_eq!(boat.due(3), NONE);
    // A lower priority moves it from one rule to another.
    let mut urgent = repeating(5);
    urgent.priorities = Some(vec![Priority::Alarm]);
    let mut warning = repeating(60);
    warning.id = "w".to_owned();
    warning.priorities = Some(vec![Priority::Warning]);
    let mut boat = Boat::with(vec![urgent, warning]);
    boat.raise(Priority::Alarm, 1);
    assert_eq!(boat.due(1), ["r"]);
    boat.raise(Priority::Warning, 2);
    assert_eq!(boat.due(2), ["w"]);
    assert_eq!(boat.due(10), NONE);
}

// Criterion 4.
#[test]
fn the_built_in_rules_sound_alarms_often_warnings_seldom_and_cautions_never() {
    let run = |priority| {
        let mut boat = Boat::with(default_rules());
        boat.raise(priority, 1);
        (1..=66).flat_map(|at| boat.due(at)).collect::<Vec<_>>()
    };
    assert_eq!(run(Priority::Alarm), vec![DEFAULT_URGENT; 14]);
    assert_eq!(run(Priority::Emergency), vec![DEFAULT_URGENT; 14]);
    assert_eq!(run(Priority::Warning), vec![DEFAULT_WARNING; 2]);
    assert_eq!(run(Priority::Caution), Vec::<String>::new());
}

// Criterion 6: the alert about a rule's failure is not given to that rule.
#[test]
fn a_rule_does_not_run_for_its_own_failure() {
    let mut boat = Boat::with(vec![rule("r"), rule("s")]);
    boat.alerts.raise(failure("r"), secs(1));
    assert_eq!(boat.due(1), ["s"]);
    boat.actions.result("r", false);
    boat.actions.result("s", false);
    assert_eq!(boat.actions.failed().collect::<Vec<_>>(), ["r", "s"]);
    boat.actions.result("r", true);
    assert_eq!(boat.actions.failed().collect::<Vec<_>>(), ["s"]);
    // A rule that goes takes its failure with it.
    boat.actions.set_rules(vec![rule("t")]);
    assert_eq!(boat.actions.failed().count(), 0);
}

// Criterion 14: it stays a warning, which the warning rules go on delivering.
#[test]
fn the_alerts_about_actions_do_not_escalate() {
    let mut boat = Boat::with(default_rules());
    boat.alerts.raise(undelivered_alert(), secs(1));
    assert_eq!(boat.due(1), [DEFAULT_WARNING]);
    assert_eq!(boat.due(400), [DEFAULT_WARNING]);
    assert_eq!(boat.alerts.cell().load()[0].priority, Priority::Warning);
}

// Criterion 8.
#[test]
fn an_alarm_that_no_rule_can_deliver_is_undelivered() {
    let mut boat = Boat::with(Vec::new());
    boat.raise(Priority::Warning, 1);
    assert!(!boat.undelivered());
    let id = boat.raise(Priority::Alarm, 2);
    assert!(boat.undelivered());
    boat.actions.set_rules(vec![rule("r")]);
    assert!(!boat.undelivered());
    boat.actions.result("r", false);
    assert!(boat.undelivered());
    boat.actions.result("r", true);
    assert!(!boat.undelivered());
    let mut other = rule("r");
    other.on = vec![Change::Ended];
    boat.actions.set_rules(vec![other]);
    assert!(boat.undelivered());
    boat.alerts
        .acknowledge(id, "crew", secs(3))
        .expect("acknowledged");
    assert!(!boat.undelivered());
    // It does not count for itself, even when it has become an alarm.
    let mut boat = Boat::with(Vec::new());
    boat.alerts.raise(
        Raise {
            priority: Priority::Alarm,
            ..undelivered_alert()
        },
        secs(1),
    );
    assert!(!boat.undelivered());
}

proptest! {
    // Criterion 9.
    #[test]
    fn no_sequence_of_calls_panics(
        calls in proptest::collection::vec((0u8..6, 0u32..5, any::<u64>()), 0..200),
    ) {
        let mut boat = Boat::with(default_rules());
        for (call, number, at) in calls {
            let at_time = Monotonic::from_nanos(at);
            let identity = condition(number, Priority::Alarm).identity;
            let id = AlertId(u64::from(number));
            match call {
                0 => { boat.alerts.raise(condition(number, Priority::Warning), at_time); }
                1 => { boat.alerts.raise(condition(number, Priority::Alarm), at_time); }
                2 => boat.alerts.end(&identity, at_time),
                3 => { let _ = boat.alerts.acknowledge(id, "x", at_time); }
                4 => { let _ = boat.alerts.silence(id, "x", at_time); }
                _ => boat.actions.result(DEFAULT_URGENT, number > 2),
            }
            let transitions = boat.alerts.drain_transitions();
            let list = boat.alerts.cell().load();
            boat.actions.observe(&transitions, &list, at_time);
            boat.actions.undelivered(&list);
        }
    }
}

// Criterion 3: news that is not the end of a silence does not bring a repeat forward, and only a
// rule that runs on `raised` takes up an alert that it was not told about.
#[test]
fn a_repeat_keeps_its_time_and_starts_only_as_the_rule_says() {
    let mut boat = Boat::with(vec![repeating(600)]);
    boat.raise(Priority::Alarm, 1);
    boat.due(1);
    boat.alerts.raise(
        Raise {
            details: Details {
                text: Some("closer".to_owned()),
                ..Details::default()
            },
            ..condition(1, Priority::Alarm)
        },
        secs(2),
    );
    assert_eq!(boat.due(3), NONE);
    let mut over = repeating(5);
    over.on = vec![Change::Ended];
    let mut boat = Boat::with(vec![over]);
    boat.raise(Priority::Alarm, 1);
    assert_eq!(boat.due(1), NONE);
    assert_eq!(boat.due(100), NONE);
}

// Criterion 12: which runs are pointless once nobody is asked any more.
#[test]
fn news_of_attention_and_repeats_call_and_the_rest_do_not() {
    let mut boat = Boat::with(vec![repeating(5)]);
    boat.raise(Priority::Alarm, 1);
    let mut observe = |at| {
        let transitions = boat.alerts.drain_transitions();
        let list = boat.alerts.cell().load();
        boat.actions.observe(&transitions, &list, secs(at))
    };
    let first = observe(1).remove(0);
    assert!(!first.repeat && first.calls());
    let again = observe(6).remove(0);
    assert!(again.repeat && again.calls());
    for (change, calls) in [
        (Change::Returned, true),
        (Change::Escalated, true),
        (Change::SilenceEnded, true),
        (Change::Updated, true),
        (Change::Unknown, true),
        (Change::Silenced, false),
        (Change::Acknowledged, false),
        (Change::Ended, false),
        (Change::Removed, false),
    ] {
        let due = Due {
            change,
            ..first.clone()
        };
        assert_eq!(due.calls(), calls, "{change:?}");
        assert!(
            Due {
                repeat: true,
                ..due
            }
            .calls()
        );
    }
}

// Criterion 13: a rule that is changed starts afresh.
#[test]
fn a_changed_rule_forgets_its_failure() {
    let mut boat = Boat::with(vec![rule("r")]);
    boat.actions.result("r", false);
    boat.actions.set_rules(vec![rule("r")]);
    assert_eq!(boat.actions.failed().count(), 1);
    boat.actions.set_rules(vec![repeating(5)]);
    assert_eq!(boat.actions.failed().count(), 0);
}
