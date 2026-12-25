//! SPEC-0109, criteria 1 to 9.

#![allow(clippy::unwrap_used)]

use engine_api::{
    Alert, CallCategory, CallFormat, Condition, DistressNature, Expansion, Position, Priority,
    Subject,
};

use super::*;

const MMSI: u32 = 338_040_079;

fn secs(seconds: u64) -> Monotonic {
    Monotonic::from_millis(seconds * 1000)
}

fn place(minutes: f64) -> Option<Position> {
    Position::from_degrees(42.0 + minutes / 60.0, -83.0).ok()
}

fn distress() -> Call {
    Call {
        format: CallFormat::Distress,
        category: Some(CallCategory::Distress),
        nature: Some(DistressNature::Sinking),
        caller: Some(MMSI),
        in_distress: Some(MMSI),
        position: place(31.0),
        time: Some((20, 19)),
        expansion: Expansion::Waiting,
        ..Call::default()
    }
}

fn general(category: CallCategory) -> Call {
    Call {
        format: CallFormat::AllShips,
        category: Some(category),
        caller: Some(MMSI),
        ..Call::default()
    }
}

#[derive(Default)]
struct Watch {
    calls: DscCalls,
    alerts: Alerts,
}

impl Watch {
    fn hears(&mut self, news: CallNews, at: u64) {
        self.calls.take(news, &mut self.alerts, secs(at));
        self.calls.tick(&mut self.alerts, secs(at));
    }

    fn call(&mut self, call: Call, at: u64) {
        self.hears(CallNews::Received(call), at);
    }

    fn list(&self) -> Vec<Alert> {
        self.alerts.cell().load().to_vec()
    }

    fn one(&self) -> Alert {
        let list = self.list();
        assert_eq!(list.len(), 1, "{}", list.len());
        list[0].clone()
    }

    fn acknowledge(&mut self, at: u64) {
        let id = self.one().id;
        self.alerts.acknowledge(id, "crew", secs(at)).unwrap();
        self.calls.tick(&mut self.alerts, secs(at));
    }

    fn end(&mut self, at: u64) -> Option<Result<(), NotEnded>> {
        let id = self.one().id;
        self.calls.end(id, "crew", &mut self.alerts, secs(at))
    }
}

fn call_of(alert: &Alert) -> Call {
    *alert.details.call.clone().unwrap()
}

// Criterion 1.
#[test]
fn a_distress_alert_is_one_emergency_and_a_repeat_adds_none() {
    let mut watch = Watch::default();
    watch.call(distress(), 1);
    watch.call(distress(), 200);
    let alert = watch.one();
    assert_eq!(alert.identity.kind, "dsc.distress");
    assert_eq!(alert.identity.subject, Subject::Target(MMSI));
    assert_eq!(alert.priority, Priority::Emergency);
    assert!(alert.details.position == place(31.0));
    assert!(call_of(&alert) == distress());
    assert_eq!(watch.alerts.drain_transitions().len(), 1);
}

// Criteria 2 and 3.
#[test]
fn the_expansion_refines_the_position_or_is_said_missing() {
    let finer = Call {
        position: place(31.4),
        expansion: Expansion::Added,
        ..distress()
    };
    let mut watch = Watch::default();
    watch.call(distress(), 1);
    watch.hears(CallNews::Expanded(finer.clone()), 2);
    assert_eq!(call_of(&watch.one()).expansion, Expansion::Added);
    assert!(watch.one().details.position == place(31.4));
    // A repeat does not take the finer position away.
    watch.call(distress(), 200);
    assert!(watch.one().details.position == place(31.4));
    assert_eq!(call_of(&watch.one()).expansion, Expansion::Added);
    let mut without = Watch::default();
    without.call(distress(), 1);
    let missing = Call {
        expansion: Expansion::Missing,
        ..distress()
    };
    without.hears(CallNews::Missing(missing), 5);
    assert_eq!(call_of(&without.one()).expansion, Expansion::Missing);
}

// Criteria 4 and 5.
#[test]
fn a_cancel_ends_it_and_raises_nothing_alone() {
    let cancel = Call {
        cancelled: true,
        position: None,
        nature: None,
        time: None,
        expansion: Expansion::None,
        ..distress()
    };
    let mut watch = Watch::default();
    watch.call(distress(), 1);
    watch.call(cancel.clone(), 2);
    let alert = watch.one();
    assert_eq!(alert.condition, Condition::Ended);
    assert!(call_of(&alert).cancelled);
    // What was known stays.
    assert!(alert.details.position == place(31.0));
    let mut alone = Watch::default();
    alone.call(cancel, 1);
    assert!(alone.list().is_empty());
}

// Criterion 6.
#[test]
fn a_relay_or_acknowledgement_alone_raises_an_emergency() {
    for (relay, acknowledgement) in [(true, false), (false, true)] {
        let mut watch = Watch::default();
        let call = Call {
            relay,
            acknowledgement,
            format: CallFormat::AllShips,
            caller: Some(2_320_000),
            category: None,
            ..distress()
        };
        watch.call(call, 1);
        assert_eq!(watch.one().priority, Priority::Emergency);
        assert_eq!(watch.one().identity.subject, Subject::Target(MMSI));
    }
}

// Criterion 7.
#[test]
fn urgency_and_safety_are_gone_once_acknowledged() {
    for (category, kind, priority) in [
        (CallCategory::Urgency, "dsc.urgency", Priority::Warning),
        (CallCategory::Safety, "dsc.safety", Priority::Caution),
    ] {
        let mut watch = Watch::default();
        watch.call(general(category), 1);
        assert_eq!(watch.one().identity.kind, kind);
        assert_eq!(watch.one().priority, priority);
        watch.acknowledge(2);
        assert!(watch.list().is_empty());
        // Heard again, it is said again: nothing tells a repeat from a new call.
        watch.call(general(category), 100);
        assert_eq!(watch.list().len(), 1);
    }
}

// Criteria 8 and 9.
#[test]
fn routine_is_nothing_and_a_call_with_nothing_still_raises() {
    let mut watch = Watch::default();
    watch.call(general(CallCategory::Routine), 1);
    watch.call(general(CallCategory::Other), 1);
    assert!(watch.list().is_empty());
    let bare = Call {
        format: CallFormat::Distress,
        ..Call::default()
    };
    watch.call(bare, 2);
    assert_eq!(watch.one().priority, Priority::Emergency);
    assert!(watch.one().details.position.is_none());
}

#[test]
fn a_person_ends_a_distress_and_its_repeats_stay_quiet() {
    let mut watch = Watch::default();
    watch.call(distress(), 1);
    assert_eq!(watch.end(2), Some(Ok(())));
    watch.acknowledge(3);
    watch.call(distress(), 200);
    watch.hears(CallNews::Expanded(distress()), 201);
    // A relay says nothing new of it.
    let relay = Call {
        relay: true,
        format: CallFormat::AllShips,
        nature: None,
        position: None,
        time: None,
        ..distress()
    };
    watch.call(relay, 202);
    assert!(watch.list().is_empty());
    // Another distress of the same vessel is news.
    let again = Call {
        time: Some((21, 5)),
        ..distress()
    };
    watch.call(again, 300);
    assert_eq!(watch.one().condition, Condition::Active);
}

#[test]
fn only_a_distress_is_ended_by_hand() {
    let mut watch = Watch::default();
    watch.call(general(CallCategory::Urgency), 1);
    assert_eq!(watch.end(2), Some(Err(NotEnded::NotByHand)));
}

fn bare_relay() -> Call {
    Call {
        format: CallFormat::AllShips,
        relay: true,
        caller: Some(2_320_000),
        position: None,
        time: None,
        expansion: Expansion::None,
        ..distress()
    }
}

#[test]
fn what_a_person_ended_speaks_again_after_ten_minutes_however_often_it_is_heard() {
    let mut watch = Watch::default();
    watch.call(distress(), 1);
    assert_eq!(watch.end(2), Some(Ok(())));
    watch.acknowledge(2);
    watch.call(distress(), 300);
    watch.call(distress(), 601);
    assert!(watch.list().is_empty());
    watch.call(distress(), 603);
    assert_eq!(watch.one().condition, Condition::Active);
}

#[test]
fn a_call_with_no_mmsi_is_never_quiet() {
    let bare = Call {
        format: CallFormat::Distress,
        ..Call::default()
    };
    let mut watch = Watch::default();
    watch.call(bare.clone(), 1);
    assert_eq!(watch.end(2), Some(Ok(())));
    watch.acknowledge(2);
    watch.call(bare, 3);
    assert_eq!(watch.one().condition, Condition::Active);
}

#[test]
fn a_relay_of_what_was_ended_says_nothing_new() {
    let mut watch = Watch::default();
    watch.call(distress(), 1);
    assert_eq!(watch.end(2), Some(Ok(())));
    watch.acknowledge(2);
    watch.call(bare_relay(), 100);
    watch.call(distress(), 200);
    assert!(watch.list().is_empty());
    // Returning later, it still knows where.
    watch.call(bare_relay(), 700);
    assert!(watch.one().details.position == place(31.0));
}

#[test]
fn a_worse_distress_sounds_again_after_it_was_acknowledged() {
    let mut watch = Watch::default();
    watch.call(distress(), 1);
    watch.acknowledge(2);
    watch.call(distress(), 100);
    assert!(watch.one().acknowledged.is_some());
    let worse = Call {
        nature: Some(DistressNature::AbandoningShip),
        ..distress()
    };
    watch.call(worse, 200);
    assert!(watch.one().acknowledged.is_none());
    assert_eq!(
        call_of(&watch.one()).nature,
        Some(DistressNature::AbandoningShip)
    );
}

#[test]
fn a_position_keeps_its_own_time() {
    let mut watch = Watch::default();
    watch.call(distress(), 1);
    let timed_only = Call {
        position: None,
        time: Some((23, 59)),
        ..distress()
    };
    watch.call(timed_only, 100);
    assert_eq!(call_of(&watch.one()).time, Some((20, 19)));
    // After the expansion, a position that has moved replaces the finer one.
    let finer = Call {
        position: place(31.4),
        expansion: Expansion::Added,
        ..distress()
    };
    watch.hears(CallNews::Expanded(finer), 101);
    let moved = Call {
        position: place(35.0),
        time: None,
        ..distress()
    };
    watch.call(moved, 200);
    assert!(watch.one().details.position == place(35.0));
    assert_eq!(call_of(&watch.one()).time, None);
}

#[test]
fn a_relay_that_names_nobody_does_not_name_the_relayer_in_distress() {
    let relay = Call {
        in_distress: None,
        ..bare_relay()
    };
    let mut watch = Watch::default();
    watch.call(relay, 1);
    assert_eq!(
        watch.one().identity.subject,
        Subject::Instance("unknown, relayed by 002320000".into())
    );
}

#[test]
fn what_was_learnt_of_a_relay_stays() {
    let mut watch = Watch::default();
    watch.call(distress(), 1);
    watch.call(bare_relay(), 100);
    watch.call(distress(), 200);
    let call = call_of(&watch.one());
    assert!(call.relay);
    assert_eq!(call.caller, Some(MMSI));
}
