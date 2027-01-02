//! SPEC-0214, criterion 6: each producer takes up its restored alerts. It leaves them unknown until
//! it has the inputs to judge, ends them when the condition is gone, and says them again, as the same
//! alert, when it is there.

use std::sync::Arc;
use std::time::Duration;

use engine_api::{
    Alert, Call, CallCategory, CallFormat, Condition, CoursePoint, DatumReport, DeviceReport,
    DeviceSays, EnginePart, Expansion, Group, Kind, Motion, Priority, Quality, StatusReport,
    Target, TargetDetails,
};
use geodesy::{Angle, Position};

use super::*;
use crate::anchor::{self, Watcher};
use crate::beacons::Beacons;
use crate::collision::{self, Assessor, Own};
use crate::datum::Datums;
use crate::device_alerts::DeviceAlerts;
use crate::dsc_calls::DscCalls;
use crate::engine_warnings::EngineWarnings;
use crate::limits::{Bound, Limit, Monitor, Sample};
use crate::own_mmsi::Check;

/// When the engine is started again.
pub(super) const AGAIN: u64 = 10_000;

pub(super) fn restart(before: &Alerts) -> Alerts {
    let mut after = Alerts::default();
    after.restore(before.cell().load().to_vec(), before.last_id(), secs(AGAIN));
    after
}

pub(super) fn list(alerts: &Alerts) -> Vec<Alert> {
    alerts.cell().load().to_vec()
}

pub(super) fn of(alerts: &Alerts, kind: &str) -> Alert {
    let found = list(alerts).into_iter().find(|a| a.identity.kind == kind);
    found.unwrap_or_else(|| panic!("no {kind} in {:?}", list(alerts)))
}

pub(super) fn condition(alerts: &Alerts, kind: &str) -> Condition {
    of(alerts, kind).condition
}

pub(super) fn north(metres: f64) -> Position {
    Position::from_degrees(45.0 + metres / 111_132.0, 7.0).expect("a position")
}

pub(super) fn anchor_watch() -> anchor::Watch {
    anchor::Watch {
        anchor: north(0.0),
        radius: 40.0,
        sector: None,
    }
}

/// A drag alarm from before the restart.
pub(super) fn dragged() -> Alerts {
    let (mut watcher, mut alerts) = (Watcher::default(), Alerts::default());
    watcher.set(Some(anchor_watch()), &mut alerts, secs(0));
    for t in 1..=20 {
        watcher.step(Some(north(60.0)), &mut alerts, secs(t));
    }
    assert_eq!(condition(&alerts, anchor::DRAG), Condition::Active);
    alerts
}

pub(super) fn watch_again(alerts: &mut Alerts) -> Watcher {
    let mut watcher = Watcher::default();
    watcher.set(Some(anchor_watch()), alerts, secs(AGAIN));
    watcher
}

#[test]
fn a_drag_alarm_waits_for_a_position_and_is_the_same_when_still_outside() {
    let before = dragged();
    let mut alerts = restart(&before);
    let mut watcher = watch_again(&mut alerts);
    watcher.step(None, &mut alerts, secs(AGAIN + 1));
    assert_eq!(condition(&alerts, anchor::DRAG), Condition::Unknown);
    watcher.step(Some(north(60.0)), &mut alerts, secs(AGAIN + 2));
    let now = of(&alerts, anchor::DRAG);
    assert_eq!(now.condition, Condition::Active);
    assert_eq!(now.id, of(&before, anchor::DRAG).id);
}

#[test]
fn a_drag_alarm_ends_after_the_boat_is_found_inside() {
    let mut alerts = restart(&dragged());
    let mut watcher = watch_again(&mut alerts);
    watcher.step(Some(north(10.0)), &mut alerts, secs(AGAIN + 1));
    assert_eq!(condition(&alerts, anchor::DRAG), Condition::Unknown);
    for t in 2..=20 {
        watcher.step(Some(north(10.0)), &mut alerts, secs(AGAIN + t));
    }
    assert_eq!(condition(&alerts, anchor::DRAG), Condition::Ended);
}

#[test]
fn a_drag_alarm_ends_when_there_is_no_watch_any_more() {
    let mut alerts = restart(&dragged());
    let mut watcher = Watcher::default();
    watcher.step(None, &mut alerts, secs(AGAIN + 1));
    assert_eq!(condition(&alerts, anchor::DRAG), Condition::Ended);
}

#[test]
fn a_watch_that_could_not_tell_stays_unknown_until_it_can() {
    let (mut watcher, mut before) = (Watcher::default(), Alerts::default());
    watcher.set(Some(anchor_watch()), &mut before, secs(0));
    for t in 1..=40 {
        watcher.step(None, &mut before, secs(t));
    }
    let id = of(&before, anchor::BLIND).id;

    let mut alerts = restart(&before);
    let mut watcher = watch_again(&mut alerts);
    watcher.step(None, &mut alerts, secs(AGAIN + 1));
    assert_eq!(condition(&alerts, anchor::BLIND), Condition::Unknown);
    for t in 2..=40 {
        watcher.step(None, &mut alerts, secs(AGAIN + t));
    }
    assert_eq!(condition(&alerts, anchor::BLIND), Condition::Active);
    assert_eq!(of(&alerts, anchor::BLIND).id, id);
    watcher.step(Some(north(0.0)), &mut alerts, secs(AGAIN + 41));
    assert_eq!(condition(&alerts, anchor::BLIND), Condition::Ended);
}

const SET: u32 = 211_000_001;
const OTHER: u32 = 244_000_002;

#[test]
fn a_wrong_mmsi_waits_for_a_transponder() {
    let (mut check, mut before) = (Check::default(), Alerts::default());
    check.set(Some(SET));
    check.said(&SourceId::new("ais"), OTHER, secs(1));
    check.step(&mut before, secs(1));

    for (says, ends) in [(SET, Condition::Ended), (OTHER, Condition::Active)] {
        let mut alerts = restart(&before);
        let mut check = Check::default();
        check.set(Some(SET));
        check.step(&mut alerts, secs(AGAIN + 1));
        assert_eq!(
            condition(&alerts, crate::own_mmsi::KIND),
            Condition::Unknown
        );
        check.said(&SourceId::new("ais"), says, secs(AGAIN + 2));
        check.step(&mut alerts, secs(AGAIN + 2));
        assert_eq!(condition(&alerts, crate::own_mmsi::KIND), ends);
    }
}

fn status(word: u16) -> StatusReport {
    StatusReport {
        part: EnginePart::Engine,
        instance: 0,
        words: [Some(word), Some(0)],
    }
}

#[test]
fn an_engine_warning_is_taken_up_and_ends_when_the_device_clears_it() {
    let (mut warnings, mut before) = (EngineWarnings::default(), Alerts::default());
    warnings.report("nmea2000:bus:abc", status(0b10), &mut before, secs(1));
    let was = of(&before, "engine.over-temperature");

    for (word, expected) in [(0, Condition::Ended), (0b10, Condition::Active)] {
        let mut alerts = restart(&before);
        let mut warnings = EngineWarnings::default();
        warnings.take_up(&list(&alerts), secs(AGAIN));
        warnings.tick(&mut alerts, secs(AGAIN + 1));
        assert_eq!(
            condition(&alerts, "engine.over-temperature"),
            Condition::Unknown
        );
        warnings.report(
            "nmea2000:bus:abc",
            status(word),
            &mut alerts,
            secs(AGAIN + 2),
        );
        let is = of(&alerts, "engine.over-temperature");
        assert_eq!((is.condition, is.id), (expected, was.id));
    }
}

pub(super) fn device(says: DeviceSays) -> DeviceReport {
    DeviceReport {
        device: "nmea2000:bus:abc".to_owned(),
        about: "1/2/0/0/abc".to_owned(),
        number: 7,
        says,
    }
}

#[test]
fn an_alert_of_a_device_is_taken_up_as_it_was() {
    let (mut devices, mut before) = (DeviceAlerts::default(), Alerts::default());
    let active = DeviceSays::Active {
        priority: Priority::Alarm,
        text: Some("Bilge".to_owned()),
        acknowledged: false,
    };
    devices.report(device(active), &mut before, secs(1));
    let was = of(&before, crate::device_alerts::KIND);

    for (says, expected) in [
        (DeviceSays::Listed, Condition::Active),
        (DeviceSays::Over, Condition::Ended),
    ] {
        let mut alerts = restart(&before);
        let mut devices = DeviceAlerts::default();
        devices.take_up(&list(&alerts), secs(AGAIN));
        devices.tick(&mut alerts, secs(AGAIN + 1));
        assert_eq!(
            of(&alerts, crate::device_alerts::KIND).condition,
            Condition::Unknown
        );
        devices.report(device(says), &mut alerts, secs(AGAIN + 2));
        let is = of(&alerts, crate::device_alerts::KIND);
        assert_eq!((is.condition, is.id), (expected, was.id));
        assert_eq!(is.details, was.details);
    }
}

#[test]
fn a_datum_caution_ends_when_its_sender_names_wgs84() {
    let report = |name: &str| DatumReport {
        source: SourceId::new("nmea0183:gps:GPDTM"),
        name: name.to_owned(),
        latitude_offset: None,
        longitude_offset: None,
        altitude_offset: None,
    };
    let (mut datums, mut before) = (Datums::default(), Alerts::default());
    datums.take(report("W72"), &mut before, secs(1));
    let mut alerts = restart(&before);
    let mut datums = Datums::default();
    datums.take_up(&list(&alerts), secs(AGAIN));
    datums.tick(&mut alerts, secs(AGAIN + 1));
    assert_eq!(condition(&alerts, crate::datum::KIND), Condition::Unknown);
    datums.take(report("W84"), &mut alerts, secs(AGAIN + 2));
    assert_eq!(condition(&alerts, crate::datum::KIND), Condition::Ended);
}

const SHIP: u32 = 244_000_001;

fn ship(metres: f64, at: u64) -> Target {
    let mut motion = Motion::new(Duration::from_secs(60));
    motion.position = Some(north(metres));
    motion.speed = Some(5.0);
    motion.course = Some(Angle::from_degrees(180.0));
    Target {
        mmsi: SHIP,
        kind: Kind::ClassA,
        own: false,
        first_heard: secs(at),
        last_heard: secs(at),
        max_future: Duration::from_secs(1),
        motion: Some(Group {
            value: motion,
            source: SourceId::new("ais"),
            received: secs(at),
            quality: Quality::Good,
        }),
        last_position: None,
        details: Arc::<TargetDetails>::default(),
        beacon: None,
    }
}

pub(super) fn own() -> Option<Own> {
    Some(Own {
        position: north(0.0),
        speed: Some(5.0),
        course: Some(Angle::from_degrees(0.0)),
    })
}

/// A collision alarm that was acknowledged before the restart.
pub(super) fn closing() -> Alerts {
    let (mut assessor, mut alerts) = (Assessor::default(), Alerts::default());
    assessor.step(own(), [ship(4000.0, 1)].iter(), &mut alerts, secs(1));
    let id = of(&alerts, collision::CPA).id;
    alerts
        .acknowledge(id, "crew", secs(2))
        .expect("acknowledged");
    alerts
}

#[test]
fn a_collision_alarm_waits_for_its_target() {
    let before = closing();
    let was = of(&before, collision::CPA);
    let mut alerts = restart(&before);
    let mut assessor = Assessor::default();
    assessor.take_up(&list(&alerts), secs(AGAIN));
    for t in 1..=120 {
        assessor.step(own(), [].iter(), &mut alerts, secs(AGAIN + t));
    }
    assert_eq!(condition(&alerts, collision::CPA), Condition::Unknown);
    let near = [ship(3000.0, AGAIN + 121)];
    assessor.step(own(), near.iter(), &mut alerts, secs(AGAIN + 121));
    let is = of(&alerts, collision::CPA);
    assert_eq!((is.condition, is.id), (Condition::Active, was.id));
    assert_eq!(is.acknowledged, was.acknowledged);
}

#[test]
fn a_collision_alarm_ends_when_its_target_has_passed() {
    let mut alerts = restart(&closing());
    let mut assessor = Assessor::default();
    assessor.take_up(&list(&alerts), secs(AGAIN));
    for t in 1..=40 {
        let astern = [ship(-3000.0, AGAIN + t)];
        assessor.step(own(), astern.iter(), &mut alerts, secs(AGAIN + t));
        let now = list(&alerts);
        let live = now.iter().find(|a| a.identity.kind == collision::CPA);
        assert!(live.is_none_or(|a| a.condition != Condition::Active), "{t}");
    }
    assert!(list(&alerts).is_empty(), "{:?}", list(&alerts));
}

fn shallow() -> Limit {
    Limit {
        name: "shallow".to_owned(),
        path: "environment.depth.belowKeel".to_owned(),
        bound: Bound::Below(3.0),
        priority: Priority::Alarm,
        delay: Duration::from_secs(5),
        margin: 0.5,
        magnitude: false,
    }
}

fn watched(alerts: &mut Alerts, limits: &[Limit], at: u64) -> Monitor {
    let mut monitor = Monitor::default();
    monitor.set(limits, alerts, secs(at));
    monitor.unreadable(&[], false, alerts, secs(at));
    monitor
}

fn samples(monitor: &mut Monitor, alerts: &mut Alerts, from: u64, to: u64, value: f64) {
    for t in from..=to {
        monitor.step(|_| Sample::Fresh(value), alerts, secs(t));
    }
}

fn aground() -> Alerts {
    let mut alerts = Alerts::default();
    let mut monitor = watched(&mut alerts, &[shallow()], 0);
    samples(&mut monitor, &mut alerts, 1, 10, 2.0);
    alerts
}

#[test]
fn a_limit_alert_waits_for_a_value() {
    let before = aground();
    let was = of(&before, crate::limits::LIMIT);
    let mut alerts = restart(&before);
    let mut monitor = watched(&mut alerts, &[shallow()], AGAIN);
    monitor.step(|_| Sample::Nothing, &mut alerts, secs(AGAIN + 1));
    assert_eq!(condition(&alerts, crate::limits::LIMIT), Condition::Unknown);
    samples(&mut monitor, &mut alerts, AGAIN + 2, AGAIN + 2, 2.0);
    let is = of(&alerts, crate::limits::LIMIT);
    assert_eq!((is.condition, is.id), (Condition::Active, was.id));
}

#[test]
fn a_limit_alert_ends_when_the_value_is_back_or_the_limit_is_gone() {
    let mut alerts = restart(&aground());
    let mut monitor = watched(&mut alerts, &[shallow()], AGAIN);
    samples(&mut monitor, &mut alerts, AGAIN + 1, AGAIN + 2, 9.0);
    assert_eq!(condition(&alerts, crate::limits::LIMIT), Condition::Unknown);
    samples(&mut monitor, &mut alerts, AGAIN + 3, AGAIN + 10, 9.0);
    assert_eq!(condition(&alerts, crate::limits::LIMIT), Condition::Ended);

    let mut alerts = restart(&aground());
    watched(&mut alerts, &[], AGAIN);
    assert_eq!(condition(&alerts, crate::limits::LIMIT), Condition::Ended);
}

#[test]
fn a_man_overboard_beacon_heard_again_is_the_same_alert() {
    let sighting = |at| crate::beacons::Sighting {
        mmsi: 972_000_001,
        beacon: engine_api::DistressBeacon::ManOverboard,
        state: None,
        position: Some(north(10.0)),
        heard: secs(at),
    };
    let (mut beacons, mut before) = (Beacons::default(), Alerts::default());
    beacons.sighted(sighting(1), &mut before, secs(1));
    let was = of(&before, "mob");
    before
        .acknowledge(was.id, "crew", secs(2))
        .expect("acknowledged");
    let mut alerts = restart(&before);
    let mut beacons = Beacons::default();
    beacons.take_up(&list(&alerts), secs(AGAIN));
    beacons.tick(&mut alerts, secs(AGAIN + 1));
    assert_eq!(condition(&alerts, "mob"), Condition::Unknown);
    beacons.sighted(sighting(AGAIN + 2), &mut alerts, secs(AGAIN + 2));
    let is = of(&alerts, "mob");
    assert_eq!((is.condition, is.id), (Condition::Active, was.id));
}

fn distress() -> Call {
    Call {
        format: CallFormat::Distress,
        category: Some(CallCategory::Distress),
        caller: Some(338_040_079),
        in_distress: Some(338_040_079),
        expansion: Expansion::Waiting,
        ..Call::default()
    }
}

#[test]
fn a_distress_that_a_person_ended_stays_quiet_when_repeated() {
    let (mut calls, mut before) = (DscCalls::default(), Alerts::default());
    calls.take(
        engine_api::CallNews::Received(distress()),
        &mut before,
        secs(AGAIN - 61),
    );
    let id = list(&before)[0].id;
    assert_eq!(
        calls.end(id, "crew", &mut before, secs(AGAIN - 60)),
        Some(Ok(()))
    );
    let mut alerts = restart(&before);
    let mut calls = DscCalls::default();
    calls.take_up(&list(&alerts), secs(AGAIN));
    calls.take(
        engine_api::CallNews::Received(distress()),
        &mut alerts,
        secs(AGAIN + 1),
    );
    assert_eq!(list(&alerts)[0].condition, Condition::Ended);
}

#[test]
fn a_course_alert_ends_when_there_is_no_course() {
    let mut navigator = crate::active_course::Navigator::default();
    let mut before = Alerts::default();
    let point = CoursePoint {
        position: north(5000.0),
        name: "Mark".to_owned(),
    };
    navigator
        .go_to(point, Some(north(0.0)), &mut before, secs(0))
        .expect("a course");
    before.raise(
        Raise {
            identity: Identity {
                kind: crate::active_course::OFF_COURSE.into(),
                subject: Subject::OwnVessel,
                origin: crate::active_course::ORIGIN,
            },
            priority: Priority::Warning,
            details: Details::default(),
        },
        secs(1),
    );
    let mut alerts = restart(&before);
    let mut navigator = crate::active_course::Navigator::default();
    navigator.tick(None, 100.0, &mut alerts, secs(AGAIN + 1));
    assert_eq!(
        condition(&alerts, crate::active_course::OFF_COURSE),
        Condition::Ended
    );
}

#[test]
fn an_arrival_stands_as_long_as_its_course() {
    let mut navigator = crate::active_course::Navigator::default();
    let mut before = Alerts::default();
    let point = CoursePoint {
        position: north(5000.0),
        name: "Mark".to_owned(),
    };
    navigator
        .go_to(point, Some(north(0.0)), &mut before, secs(0))
        .expect("a course");
    let fix = |metres| {
        Some(crate::active_course::Fix {
            position: north(metres),
            speed: None,
            course: None,
            variation: None,
        })
    };
    navigator.tick(fix(4990.0), 100.0, &mut before, secs(1));
    let was = of(&before, crate::active_course::ARRIVAL);
    let saved = navigator.saved();

    let mut alerts = restart(&before);
    let mut navigator = crate::active_course::Navigator::default();
    navigator.restore(saved);
    navigator.tick(None, 100.0, &mut alerts, secs(AGAIN + 1));
    let is = of(&alerts, crate::active_course::ARRIVAL);
    assert_eq!((is.condition, is.id), (Condition::Active, was.id));
}

#[test]
fn a_compass_caution_waits_for_a_position_and_a_date() {
    let identity = Identity {
        kind: crate::variation::UNRELIABLE.into(),
        subject: Subject::OwnVessel,
        origin: crate::variation::ORIGIN,
    };
    let mut before = Alerts::default();
    before.raise(
        Raise {
            identity,
            priority: Priority::Caution,
            details: Details::default(),
        },
        secs(1),
    );
    let mut alerts = restart(&before);
    let mut store = crate::store::Store::new(crate::store::Config::new());
    let mut variation = crate::variation::MagneticVariation::default();
    variation.update(&mut store, &mut alerts, secs(AGAIN + 1), None);
    assert_eq!(
        condition(&alerts, crate::variation::UNRELIABLE),
        Condition::Unknown
    );
}

#[test]
fn what_a_person_ended_long_before_the_restart_may_alarm_again() {
    let sighting = |at| crate::beacons::Sighting {
        mmsi: 972_000_001,
        beacon: engine_api::DistressBeacon::ManOverboard,
        state: None,
        position: None,
        heard: secs(at),
    };
    for (ended, alarms) in [(AGAIN - 3600, true), (AGAIN - 60, false)] {
        let (mut beacons, mut before) = (Beacons::default(), Alerts::default());
        beacons.sighted(sighting(ended - 1), &mut before, secs(ended - 1));
        let id = list(&before)[0].id;
        assert_eq!(beacons.end(id, "crew", &mut before, secs(ended)), Ok(()));
        let mut alerts = restart(&before);
        let mut beacons = Beacons::default();
        beacons.take_up(&list(&alerts), secs(AGAIN));
        beacons.sighted(sighting(AGAIN + 1), &mut alerts, secs(AGAIN + 1));
        assert_eq!(
            condition(&alerts, "mob") == Condition::Active,
            alarms,
            "{ended}"
        );
    }
}

#[test]
fn a_rate_limit_is_judged_only_with_values_from_its_whole_time() {
    let falls = Limit {
        name: "glass".to_owned(),
        bound: Bound::Falls {
            by: 4.0,
            over: Duration::from_secs(600),
        },
        delay: Duration::ZERO,
        ..shallow()
    };
    let mut before = Alerts::default();
    let mut monitor = watched(&mut before, std::slice::from_ref(&falls), 0);
    samples(&mut monitor, &mut before, 1, 2, 20.0);
    samples(&mut monitor, &mut before, 3, 4, 10.0);
    let mut alerts = restart(&before);
    let mut monitor = watched(&mut alerts, std::slice::from_ref(&falls), AGAIN);
    // The first value comes long after the start.
    let from = AGAIN + 3600;
    samples(&mut monitor, &mut alerts, from, from + 599, 10.0);
    assert_eq!(condition(&alerts, crate::limits::LIMIT), Condition::Unknown);
    samples(&mut monitor, &mut alerts, from + 600, from + 602, 10.0);
    assert_eq!(condition(&alerts, crate::limits::LIMIT), Condition::Ended);
}

#[test]
fn an_acknowledged_collision_alarm_of_a_ship_never_heard_again_goes() {
    let mut alerts = restart(&closing());
    let mut assessor = Assessor::default();
    assessor.take_up(&list(&alerts), secs(AGAIN));
    let wait = collision::LOST_AFTER.as_secs() + 2;
    for t in 1..=wait {
        assessor.step(own(), [].iter(), &mut alerts, secs(AGAIN + t));
    }
    assert!(list(&alerts).is_empty(), "{:?}", list(&alerts));
}

#[test]
fn a_course_that_cannot_be_read_ends_no_alert() {
    let identity = Identity {
        kind: crate::active_course::ARRIVAL.into(),
        subject: Subject::OwnVessel,
        origin: crate::active_course::ORIGIN,
    };
    let mut before = Alerts::default();
    before.raise(
        Raise {
            identity,
            priority: Priority::Caution,
            details: Details::default(),
        },
        secs(1),
    );
    let mut alerts = restart(&before);
    let mut navigator = crate::active_course::Navigator::default();
    navigator.cannot_read();
    navigator.tick(None, 100.0, &mut alerts, secs(AGAIN + 1));
    assert_eq!(
        condition(&alerts, crate::active_course::ARRIVAL),
        Condition::Unknown
    );
}
