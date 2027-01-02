//! SPEC-0214, criteria 1, 2 and 6: the edges of what is taken up after a restart, and what is not.

use std::time::Duration;

use engine_api::{
    Call, CallCategory, CallFormat, Condition, DeviceSays, EnginePart, Fault, FaultReport, Priority,
};

use super::producers::{
    AGAIN, anchor_watch, closing, condition, device, dragged, list, north, of, own, restart,
    watch_again,
};
use super::*;
use crate::actions::{Actions, UNDELIVERED, default_rules};
use crate::anchor::{self, Watch, Watcher};
use crate::beacons::{self, Beacons};
use crate::collision::{self, Assessor};
use crate::device_alerts::{self, DeviceAlerts};
use crate::dsc_calls::{self, DscCalls};
use crate::engine_warnings::EngineWarnings;
use crate::limits::Monitor;
use engine_api::AlertId;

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

fn named(kind: &'static str, origin: Origin) -> Identity {
    Identity {
        kind: kind.into(),
        subject: Subject::OwnVessel,
        origin,
    }
}

fn raised(identity: Identity, priority: Priority) -> Raise {
    Raise {
        identity,
        priority,
        details: Details::default(),
    }
}

fn engine(name: &'static str) -> Origin {
    Origin::Engine(name.into())
}

// Criterion 1: an id or an identity is restored once.
#[test]
fn what_is_saved_twice_is_restored_once() {
    let mut before = Alerts::default();
    before.raise(raised(named("a", engine("x")), Priority::Alarm), secs(1));
    before.raise(raised(named("b", engine("x")), Priority::Alarm), secs(1));
    let [first, second] = <[_; 2]>::try_from(list(&before)).expect("two");
    let mut same_id = second.clone();
    same_id.id = first.id;
    let mut same_identity = first.clone();
    same_identity.id = second.id;
    for twin in [same_id, same_identity] {
        let mut after = Alerts::default();
        after.restore(vec![first.clone(), twin], 2, secs(100));
        assert_eq!(list(&after).len(), 1);
    }
}

// Criteria 1 and 2.
#[test]
fn each_alert_that_was_active_is_told_as_unknown_and_the_last_id_holds() {
    let mut before = Alerts::default();
    for kind in ["a", "b", "c"] {
        before.raise(raised(named(kind, engine("x")), Priority::Alarm), secs(1));
    }
    let mut after = Alerts::default();
    after.restore(list(&before), 9, secs(100));
    assert_eq!(after.last_id(), 9);
    let told: Vec<_> = after
        .drain_transitions()
        .iter()
        .map(|t| t.alert.identity.kind.to_string())
        .collect();
    assert_eq!(told, ["a", "b", "c"]);
}

// Criterion 2: only an escalation that happened holds.
#[test]
fn a_restored_alert_takes_the_priority_its_producer_now_gives_it() {
    let mut before = Alerts::default();
    before.raise(raised(named("a", engine("x")), Priority::Alarm), secs(1));
    let mut after = restart(&before);
    after.raise(
        raised(named("a", engine("x")), Priority::Caution),
        secs(AGAIN + 1),
    );
    assert_eq!(list(&after)[0].priority, Priority::Caution);
}

// Criterion 6.
#[test]
fn a_watch_moved_after_a_restart_ends_the_alarm_of_the_old_one() {
    let mut alerts = restart(&dragged());
    let mut watcher = watch_again(&mut alerts);
    watcher.set(
        Some(Watch {
            anchor: north(500.0),
            radius: 40.0,
            sector: None,
        }),
        &mut alerts,
        secs(AGAIN + 1),
    );
    assert_eq!(condition(&alerts, anchor::DRAG), Condition::Ended);
}

// Criterion 6.
#[test]
fn a_watch_that_cannot_be_read_ends_no_alarm() {
    let mut alerts = restart(&dragged());
    let mut watcher = Watcher::default();
    watcher.unreadable(true);
    watcher.step(None, &mut alerts, secs(AGAIN + 1));
    assert_eq!(condition(&alerts, anchor::DRAG), Condition::Unknown);
}

// Criterion 6.
#[test]
fn a_restored_blind_watch_ends_on_the_first_position() {
    let (mut watcher, mut before) = (Watcher::default(), Alerts::default());
    watcher.set(Some(anchor_watch()), &mut before, secs(0));
    for t in 1..=40 {
        watcher.step(None, &mut before, secs(t));
    }
    let mut alerts = restart(&before);
    let mut watcher = watch_again(&mut alerts);
    watcher.step(Some(north(0.0)), &mut alerts, secs(AGAIN + 1));
    assert_eq!(condition(&alerts, anchor::BLIND), Condition::Ended);
}

fn ended_by_hand(at: u64) -> Alerts {
    let sighting = crate::beacons::Sighting {
        mmsi: 972_000_001,
        beacon: engine_api::DistressBeacon::ManOverboard,
        state: None,
        position: None,
        heard: secs(at - 1),
    };
    let (mut beacons, mut alerts) = (Beacons::default(), Alerts::default());
    beacons.sighted(sighting, &mut alerts, secs(at - 1));
    let id = list(&alerts)[0].id;
    assert_eq!(beacons.end(id, "crew", &mut alerts, secs(at)), Ok(()));
    alerts
}

// Criterion 6: remembered for as long as it would have been without the restart, and no longer.
#[test]
fn a_beacon_ended_exactly_as_long_ago_as_it_is_remembered_may_alarm() {
    let mut alerts = restart(&ended_by_hand(AGAIN - beacons::SILENT_AFTER.as_secs()));
    let mut beacons = Beacons::default();
    beacons.take_up(&list(&alerts), secs(AGAIN));
    beacons.sighted(
        crate::beacons::Sighting {
            mmsi: 972_000_001,
            beacon: engine_api::DistressBeacon::ManOverboard,
            state: None,
            position: None,
            heard: secs(AGAIN),
        },
        &mut alerts,
        secs(AGAIN),
    );
    assert_eq!(condition(&alerts, "mob"), Condition::Active);
}

fn call() -> Call {
    Call {
        format: CallFormat::Distress,
        category: Some(CallCategory::Distress),
        caller: Some(338_040_079),
        in_distress: Some(338_040_079),
        ..Call::default()
    }
}

/// A distress ended at `at`, by `actor` if a person did, and then repeated after the restart.
fn repeated(at: u64, actor: Option<&str>) -> Condition {
    let (mut calls, mut before) = (DscCalls::default(), Alerts::default());
    let news = || engine_api::CallNews::Received(call());
    calls.take(news(), &mut before, secs(at - 1));
    let alert = list(&before)[0].clone();
    match actor {
        Some(actor) => {
            assert_eq!(
                calls.end(alert.id, actor, &mut before, secs(at)),
                Some(Ok(()))
            );
        }
        None => before.end(&alert.identity, secs(at)),
    }
    let mut alerts = restart(&before);
    let mut calls = DscCalls::default();
    calls.take_up(&list(&alerts), secs(AGAIN));
    calls.take(news(), &mut alerts, secs(AGAIN));
    condition(&alerts, "dsc.distress")
}

// Criterion 6.
#[test]
fn only_a_distress_that_a_person_ended_lately_stays_quiet() {
    assert_eq!(repeated(AGAIN - 60, Some("crew")), Condition::Ended);
    assert_eq!(repeated(AGAIN - 60, None), Condition::Active);
    let long_ago = AGAIN - dsc_calls::QUIET.as_secs();
    assert_eq!(repeated(long_ago, Some("crew")), Condition::Active);
}

// Criterion 6.
#[test]
fn a_device_alert_keeps_what_the_device_had_acknowledged_and_an_ended_one_stays() {
    let active = |acknowledged| DeviceSays::Active {
        priority: Priority::Alarm,
        text: Some("Bilge".to_owned()),
        acknowledged,
    };
    let (mut devices, mut before) = (DeviceAlerts::default(), Alerts::default());
    devices.report(device(active(true)), &mut before, secs(1));
    let was = of(&before, device_alerts::KIND);
    let mut alerts = restart(&before);
    let mut devices = DeviceAlerts::default();
    devices.take_up(&list(&alerts), secs(AGAIN));
    devices.report(device(DeviceSays::Listed), &mut alerts, secs(AGAIN + 1));
    assert_eq!(of(&alerts, device_alerts::KIND).details, was.details);

    let (mut devices, mut before) = (DeviceAlerts::default(), Alerts::default());
    devices.report(device(active(false)), &mut before, secs(1));
    devices.report(device(DeviceSays::Over), &mut before, secs(2));
    let mut alerts = restart(&before);
    let mut devices = DeviceAlerts::default();
    devices.take_up(&list(&alerts), secs(AGAIN));
    devices.report(device(DeviceSays::Listed), &mut alerts, secs(AGAIN + 1));
    devices.tick(&mut alerts, secs(AGAIN + 3600));
    assert_eq!(condition(&alerts, device_alerts::KIND), Condition::Ended);
}

// Criterion 6.
#[test]
fn a_ship_never_heard_again_is_given_up_exactly_when_it_is_lost() {
    let mut alerts = restart(&closing());
    let mut assessor = Assessor::default();
    assessor.take_up(&list(&alerts), secs(AGAIN));
    let lost = AGAIN + collision::LOST_AFTER.as_secs();
    assessor.step(own(), [].iter(), &mut alerts, secs(lost - 1));
    assert_eq!(list(&alerts).len(), 1);
    assessor.step(own(), [].iter(), &mut alerts, secs(lost));
    assert!(list(&alerts).is_empty(), "{:?}", list(&alerts));
}

// Criterion 6.
#[test]
fn a_restored_caution_of_no_collision_watch_waits_for_our_own_way() {
    let mut before = Alerts::default();
    before.raise(
        raised(
            named(collision::NOT_WATCHING, collision::ORIGIN),
            Priority::Caution,
        ),
        secs(1),
    );
    let mut alerts = restart(&before);
    let mut assessor = Assessor::default();
    assessor.take_up(&list(&alerts), secs(AGAIN));
    assessor.step(None, [].iter(), &mut alerts, secs(AGAIN + 1));
    assert_eq!(
        condition(&alerts, collision::NOT_WATCHING),
        Condition::Unknown
    );
    assessor.step(own(), [].iter(), &mut alerts, secs(AGAIN + 2));
    assert_eq!(
        condition(&alerts, collision::NOT_WATCHING),
        Condition::Ended
    );
}

// Criterion 6: the limits end only what is theirs.
#[test]
fn the_limits_end_no_alert_of_another_producer() {
    let mut alerts = restart(&dragged());
    Monitor::default().unreadable(&[], false, &mut alerts, secs(AGAIN));
    assert_eq!(condition(&alerts, anchor::DRAG), Condition::Unknown);
}

// Criterion 6.
#[test]
fn a_rule_is_untried_until_it_has_run_and_an_alert_it_takes_is_not_untold() {
    let mut actions = Actions::default();
    let mut rules = default_rules();
    let id = rules[0].id.clone();
    rules[1].enabled = false;
    let off = rules[1].id.clone();
    actions.set_rules(rules);
    assert!(actions.untried(&id));
    assert!(!actions.untried(&off));
    assert!(!actions.untried("none"));

    let mut alerts = Alerts::default();
    alerts.raise(raised(named("a", engine("x")), Priority::Alarm), secs(1));
    assert!(actions.undelivered_untold(&list(&alerts)));

    // Not one that is less urgent, not the one about delivery, not one that no longer asks.
    for (kind, priority) in [("a", Priority::Warning), (UNDELIVERED, Priority::Alarm)] {
        let mut alerts = Alerts::default();
        alerts.raise(raised(named(kind, engine("x")), priority), secs(1));
        assert!(!actions.undelivered_untold(&list(&alerts)), "{kind}");
    }
    let mut taken = Alerts::default();
    let raised_id = taken.raise(raised(named("a", engine("x")), Priority::Alarm), secs(1));
    taken
        .acknowledge(raised_id.expect("raised"), "crew", secs(2))
        .expect("acknowledged");
    assert!(!actions.undelivered_untold(&list(&taken)));

    actions.result(&id, true);
    assert!(!actions.untried(&id));
    assert!(!actions.undelivered_untold(&list(&alerts)));
}

// Criterion 6: only a rule that takes the alert announces it.
#[test]
fn a_rule_announces_only_what_it_takes() {
    let mut actions = Actions::default();
    actions.set_rules(default_rules());
    let mut alerts = Alerts::default();
    alerts.raise(raised(named("a", engine("x")), Priority::Caution), secs(1));
    assert_eq!(actions.announce(&list(&alerts), secs(2)), []);
    let mut rules = default_rules();
    for rule in &mut rules {
        rule.on = vec![engine_api::Change::Returned];
    }
    actions.set_rules(rules);
    let mut alerts = Alerts::default();
    alerts.raise(raised(named("a", engine("x")), Priority::Alarm), secs(1));
    assert_eq!(actions.announce(&list(&alerts), secs(2)), []);
}

// Criterion 6: a restored fault is ended by the list that no longer has it.
#[test]
fn a_restored_fault_that_the_device_no_longer_lists_ends() {
    let (mut warnings, mut before) = (EngineWarnings::default(), Alerts::default());
    warnings.faults("nmea2000:a:0", &codes(&[1]), &mut before, secs(1));
    let kind = list(&before)[0].identity.kind.clone();
    let mut alerts = restart(&before);
    let mut warnings = EngineWarnings::default();
    warnings.take_up(&list(&alerts), secs(AGAIN));
    warnings.faults("nmea2000:a:0", &codes(&[]), &mut alerts, secs(AGAIN + 1));
    assert_eq!(condition(&alerts, &kind), Condition::Ended);
}

// Criterion 6: with a position and a date the compass can be judged, so the caution goes.
#[test]
fn a_restored_compass_caution_ends_once_it_can_be_judged() {
    let identity = named(crate::variation::UNRELIABLE, crate::variation::ORIGIN);
    let mut before = Alerts::default();
    before.raise(raised(identity, Priority::Caution), secs(1));
    let mut alerts = restart(&before);
    let key = engine_api::Key::own("navigation.position").expect("a key");
    let settings = crate::store::PathConfig::new(Duration::from_secs(2)).expect("a timeout");
    let config = crate::store::Config::new().with_path(key.clone(), settings);
    let mut store = crate::store::Store::new(config);
    let now = secs(AGAIN + 1);
    let position = north(0.0);
    store.apply(
        now,
        &key,
        &SourceId::new("gps"),
        crate::store::Report::good(engine_api::Value::Position(position)),
    );
    store.tick(now);
    let mut variation = crate::variation::MagneticVariation::default();
    let mut text = String::from("2025.0 TEST 01/01/2025\n");
    for n in 1..=12 {
        for m in 0..=n {
            let g = if (n, m) == (1, 0) { -29_000.0 } else { 0.0 };
            text.push_str(&format!("{n} {m} {g} 0 0 0\n"));
        }
    }
    text.push_str("999999\n");
    let model = geodesy::magnetic::Model::read(text.as_bytes()).expect("a model");
    variation.set_models(geodesy::magnetic::Models::default().with(model));
    let date = geodesy::magnetic::Date::from_year(2026.0);
    variation.update(&mut store, &mut alerts, now, date);
    assert_eq!(
        condition(&alerts, crate::variation::UNRELIABLE),
        Condition::Ended
    );
}

// SPEC-0110, criterion 22: an alert returns under its old id only when that is free.
#[test]
fn an_id_is_reopened_only_when_it_is_free() {
    let mut alerts = Alerts::default();
    let a = raised(named("a", engine("x")), Priority::Alarm);
    let first = alerts.raise(a.clone(), secs(1)).expect("raised");
    let b = raised(named("b", engine("x")), Priority::Alarm);
    // Taken by another, and never given.
    assert_ne!(alerts.reopen(first, b.clone(), secs(2)), Some(first));
    let c = raised(named("c", engine("x")), Priority::Alarm);
    let never = AlertId(90);
    assert_ne!(alerts.reopen(never, c, secs(2)), Some(never));
    // The identity is live.
    assert_eq!(alerts.reopen(never, a.clone(), secs(2)), Some(first));
    alerts.acknowledge(first, "crew", secs(3)).expect("taken");
    alerts.end(&a.identity, secs(4));
    assert_eq!(alerts.reopen(first, a, secs(5)), Some(first));
}
