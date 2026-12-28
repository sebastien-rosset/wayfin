//! Tests for SPEC-0066 (AIS targets in the store), through the store. Every limit is written out, not
//! read from the code under test.

use engine_api::{AidLine, Arrival, Freshness, SafetyMessage};
use geodesy::Angle;
use proptest::prelude::*;

use super::*;
use crate::store::Config;
use crate::store::Report;
use crate::store::Snapshot;
use crate::store::Store;
use engine_api::{Key, Value};
use engine_api::{Motion, Position, SafetyText, Static};

const SHIP: u32 = 211_000_001;
const MOB: u32 = 972_000_001;
const MINUTE: u64 = 60;
const DAY: u64 = 24 * 60 * MINUTE;

fn secs(seconds: u64) -> Monotonic {
    Monotonic::from_secs(seconds)
}

fn first() -> SourceId {
    SourceId::new("nmea0183:own:AIVDM")
}

fn second() -> SourceId {
    SourceId::new("nmea0183:feed:AIVDM")
}

fn store() -> Store {
    Store::new(Config::new().with_devices(vec!["nmea0183:own:".into(), "nmea0183:feed:".into()]))
}

fn place(latitude: f64) -> Position {
    Position::from_degrees(latitude, 5.0).expect("a position")
}

fn motion(latitude: f64) -> MotionReport {
    MotionReport {
        motion: Motion {
            position: Some(place(latitude)),
            ..Motion::new(Duration::from_secs(60))
        },
        outdated: false,
        second: None,
        replaces: Replaces::Always,
    }
}

fn moves(report: MotionReport) -> TargetReport {
    TargetReport {
        kind: Some(KindReport::Is(Kind::ClassA)),
        motion: Some(report),
        ..TargetReport::default()
    }
}

fn named(name: &str) -> TargetReport {
    TargetReport {
        name: Some(Some(name.into())),
        ..TargetReport::default()
    }
}

fn beacon(state: BeaconState) -> TargetReport {
    TargetReport {
        beacon: Some(state),
        ..TargetReport::default()
    }
}

/// The snapshot after a tick that publishes.
fn at(store: &mut Store, seconds: u64) -> Arc<Snapshot> {
    store.tick(secs(seconds));
    store.cell().load()
}

fn position(snapshot: &Snapshot, now: u64) -> Option<Position> {
    let target = snapshot.target(SHIP).expect("the ship");
    target
        .motion(secs(now))
        .expect("a motion")
        .group
        .value
        .position
}

// Criterion 2.
#[test]
fn messages_of_one_mmsi_make_one_target_in_either_order() {
    for name_first in [false, true] {
        let mut store = store();
        let (moved, name) = if name_first { (12, 10) } else { (10, 12) };
        let mut reports = [(moved, moves(motion(1.0))), (name, named("ANNA"))];
        reports.sort_by_key(|(time, _)| *time);
        for (time, report) in reports {
            store.apply_target(secs(time), SHIP, &first(), report);
        }
        let snapshot = at(&mut store, 12);
        assert_eq!(snapshot.targets().len(), 1);
        let target = snapshot.target(SHIP).expect("the ship");
        assert_eq!(target.mmsi(), SHIP);
        assert_eq!(target.context(), "urn:mrn:imo:mmsi:211000001");
        assert_eq!(
            (target.first_heard(), target.last_heard()),
            (secs(10), secs(12))
        );
        let group = target.motion(secs(12)).expect("a motion").group;
        assert_eq!((group.received, &group.source), (secs(moved), &first()));
        let group = target.name().expect("a name");
        assert_eq!(
            (group.value.as_deref(), group.received),
            (Some("ANNA"), secs(name))
        );
        assert_eq!(target.kind(), Kind::ClassA);
        assert!(snapshot.target(SHIP + 1).is_none());
    }
}

#[test]
fn the_context_has_nine_digits() {
    let mut store = store();
    store.apply_target(secs(1), 2_111_234, &first(), named("COAST"));
    let snapshot = at(&mut store, 1);
    let target = snapshot.target(2_111_234).expect("a target");
    assert_eq!(target.context(), "urn:mrn:imo:mmsi:002111234");
}

#[test]
fn targets_are_listed_by_mmsi() {
    let mut store = store();
    for mmsi in [300, 100, 200] {
        store.apply_target(secs(1), mmsi, &first(), named("X"));
    }
    let snapshot = at(&mut store, 1);
    let list: Vec<u32> = snapshot.targets().map(Target::mmsi).collect();
    assert_eq!(list, [100, 200, 300]);
}

// Criterion 2: what decides the kind.
#[test]
fn the_kind_is_what_the_last_report_that_knows_says() {
    let mut store = store();
    let kind = |kind| TargetReport {
        kind,
        name: Some(None),
        ..TargetReport::default()
    };
    let steps = [
        (None, Kind::Unknown),
        (Some(KindReport::Perhaps(Kind::ClassA)), Kind::ClassA),
        (Some(KindReport::Is(Kind::Aircraft)), Kind::Aircraft),
        (Some(KindReport::Perhaps(Kind::ClassA)), Kind::Aircraft),
        (None, Kind::Aircraft),
        (Some(KindReport::Is(Kind::ClassB)), Kind::ClassB),
    ];
    for (time, (report, expected)) in (1..).zip(steps) {
        store.apply_target(secs(time), SHIP, &first(), kind(report));
        let snapshot = at(&mut store, time);
        assert_eq!(snapshot.target(SHIP).map(Target::kind), Some(expected));
    }
    // A report that came late does not turn the kind back.
    store.apply_target(
        secs(1),
        SHIP,
        &first(),
        kind(Some(KindReport::Is(Kind::Aircraft))),
    );
    let snapshot = at(&mut store, 10);
    assert_eq!(snapshot.target(SHIP).map(Target::kind), Some(Kind::ClassB));
}

#[test]
fn a_beacon_is_a_beacon_whatever_it_sends() {
    let expected = [
        (970_000_001, DistressBeacon::Sart),
        (972_999_999, DistressBeacon::ManOverboard),
        (974_000_000, DistressBeacon::Epirb),
    ];
    for (mmsi, beacon) in expected {
        let mut store = store();
        store.apply_target(secs(1), mmsi, &first(), moves(motion(1.0)));
        let snapshot = at(&mut store, 1);
        let target = snapshot.target(mmsi).expect("a target");
        assert_eq!(target.kind(), Kind::Distress(beacon));
    }
    for mmsi in [969_999_999, 971_000_000, 973_000_000, 975_000_000] {
        assert_eq!(DistressBeacon::of(mmsi), None);
    }
}

// Criterion 3.
#[test]
fn a_motion_replaces_the_whole_motion() {
    let mut store = store();
    let mut with_heading = motion(1.0);
    with_heading.motion.heading = Some(Angle::from_degrees(90.0));
    store.apply_target(secs(1), SHIP, &first(), moves(with_heading));
    store.apply_target(secs(2), SHIP, &first(), moves(motion(2.0)));
    let snapshot = at(&mut store, 2);
    let motion = snapshot
        .target(SHIP)
        .and_then(|t| t.motion(secs(2)))
        .expect("a motion");
    assert_eq!(motion.group.value.heading, None);
    assert_eq!(motion.group.value.position, Some(place(2.0)));
}

// Criterion 3.
#[test]
fn a_message_without_a_call_sign_field_keeps_the_call_sign() {
    let data = |call_sign: Option<&str>, imo, has_call_sign| TargetReport {
        data: Some(StaticReport {
            data: Static {
                call_sign: call_sign.map(Into::into),
                imo,
                ..Static::default()
            },
            has_call_sign,
        }),
        ..TargetReport::default()
    };
    let steps = [
        (data(None, None, false), None, None),
        (data(Some("DABC"), Some(9), true), Some("DABC"), Some(9)),
        (data(None, None, false), Some("DABC"), None),
        (data(None, None, true), None, None),
    ];
    let mut store = store();
    for (time, (report, call_sign, imo)) in (1..).zip(steps) {
        store.apply_target(secs(time), SHIP, &first(), report);
        let snapshot = at(&mut store, time);
        let held = &snapshot
            .target(SHIP)
            .and_then(Target::data)
            .expect("data")
            .value;
        assert_eq!((held.call_sign.as_deref(), held.imo), (call_sign, imo));
    }
}

// Criterion 4.
#[test]
fn a_position_that_is_not_current_is_only_the_last_known_one() {
    let mut inoperative = motion(2.0);
    inoperative.motion.fix = Some(Fix::Inoperative);
    let mut outdated = motion(2.0);
    outdated.outdated = true;
    let mut none = motion(2.0);
    none.motion.position = None;
    for (report, gives) in [(inoperative, true), (outdated, true), (none, false)] {
        for after_a_good_one in [false, true] {
            let mut store = store();
            if after_a_good_one {
                store.apply_target(secs(1), SHIP, &first(), moves(motion(1.0)));
            }
            store.apply_target(secs(5), SHIP, &second(), moves(report));
            // The second connection waits for its turn.
            store.apply_target(secs(6), SHIP, &first(), moves(report));
            let snapshot = at(&mut store, 6);
            assert_eq!(position(&snapshot, 6), None);
            let last = snapshot.target(SHIP).and_then(Target::last_position);
            let last = last.map(|last| (last.value.position, last.received));
            let expected = match (gives, after_a_good_one) {
                (true, false) => Some((place(2.0), secs(5))),
                (true, true) => Some((place(2.0), secs(6))),
                (false, true) => Some((place(1.0), secs(1))),
                (false, false) => None,
            };
            assert_eq!(last, expected);
        }
    }
}

// Criterion 4: an old position does not get younger by being repeated.
#[test]
fn a_position_that_is_lost_keeps_the_time_it_was_last_current() {
    let mut store = store();
    let mut lost = motion(1.0);
    lost.motion.fix = Some(Fix::Inoperative);
    store.apply_target(secs(1), MOB, &first(), moves(motion(1.0)));
    store.apply_target(secs(2), MOB, &first(), moves(motion(1.0)));
    store.apply_target(secs(300), MOB, &first(), moves(lost));
    let snapshot = at(&mut store, 300);
    let last = snapshot
        .target(MOB)
        .and_then(Target::last_position)
        .expect("a place");
    assert_eq!(last.received, secs(2), "a current one does");
}

#[test]
fn an_old_position_does_not_get_younger_by_being_rounded() {
    let mut exact = motion(1.0);
    exact.motion.fix = Some(Fix::Inoperative);
    let mut coarse = motion(1.0);
    coarse.motion.coarse = true;
    coarse.motion.position = Some(
        Position::from_degrees(
            place(1.0).latitude_degrees() + 0.0008,
            place(1.0).longitude_degrees() - 0.0008,
        )
        .expect("a place"),
    );
    coarse.outdated = true;
    coarse.replaces = Replaces::Coarse;
    let last = |store: &mut Store, second| {
        let snapshot = at(store, second);
        let last = snapshot.target(SHIP).and_then(Target::last_position);
        last.map(|last| (last.value.position, last.value.coarse, last.received))
    };

    // The exact place stays, with the time at which it was current.
    let mut store = store();
    store.apply_target(secs(1), SHIP, &first(), moves(motion(1.0)));
    for second in (30..600).step_by(30) {
        let report = if second % 60 == 0 { &coarse } else { &exact };
        store.tick(secs(second - 1));
        store.apply_target(secs(second), SHIP, &first(), moves(*report));
        assert_eq!(last(&mut store, second), Some((place(1.0), false, secs(1))));
    }
    // Somewhere else is news.
    let mut elsewhere = exact;
    elsewhere.motion.position = Some(place(2.0));
    store.tick(secs(600 - 1));
    store.apply_target(secs(600), SHIP, &first(), moves(elsewhere));
    assert_eq!(last(&mut store, 600), Some((place(2.0), false, secs(600))));
    // Also when it is rounded, and in one direction only: 0.002 degrees is more than a tenth of a minute.
    for (second, latitude, longitude) in [(630, 2.002, 5.0), (660, 2.002, 5.002)] {
        let mut near = coarse;
        near.replaces = Replaces::Always;
        let place = Position::from_degrees(latitude, longitude).expect("a place");
        near.motion.position = Some(place);
        store.tick(secs(second - 1));
        store.apply_target(secs(second), SHIP, &first(), moves(near));
        assert_eq!(last(&mut store, second), Some((place, true, secs(second))));
    }

    // The exact one makes the rounded one better, and no younger.
    let mut store = self::store();
    store.apply_target(secs(1), SHIP, &first(), moves(coarse));
    assert!(last(&mut store, 1).is_some_and(|(_, coarse, _)| coarse));
    store.tick(secs(30 - 1));
    store.apply_target(secs(30), SHIP, &first(), moves(exact));
    assert_eq!(last(&mut store, 30), Some((place(1.0), false, secs(1))));
}

#[test]
fn speed_and_course_of_a_system_that_does_not_work_are_suspect() {
    let mut lost = motion(1.0);
    lost.motion.fix = Some(Fix::Inoperative);
    let mut old = motion(1.0);
    old.outdated = true;
    for report in [lost, old] {
        let mut store = store();
        store.apply_target(secs(1), SHIP, &first(), moves(report));
        let snapshot = at(&mut store, 1);
        let target = snapshot.target(SHIP).expect("the ship");
        let motion = target.motion(secs(1)).expect("a motion");
        assert_eq!(motion.group.quality, Quality::Suspect);
        assert!(motion.group.value.position.is_none());
    }
}

#[test]
fn a_position_by_hand_or_dead_reckoning_is_current_and_suspect() {
    for (fix, quality) in [
        (Some(Fix::Manual), Quality::Suspect),
        (Some(Fix::DeadReckoning), Quality::Suspect),
        (Some(Fix::Live), Quality::Good),
        (None, Quality::Good),
    ] {
        let mut store = store();
        let mut report = motion(1.0);
        report.motion.fix = fix;
        store.apply_target(secs(1), SHIP, &first(), moves(report));
        let snapshot = at(&mut store, 1);
        assert_eq!(position(&snapshot, 1), Some(place(1.0)));
        let target = snapshot.target(SHIP).expect("the ship");
        assert_eq!(
            target.motion(secs(1)).expect("a motion").group.quality,
            quality
        );
        assert_eq!(target.last_position().expect("a place").quality, quality);
    }
}

// Criterion 5, and the corners of an area.
#[test]
fn a_motion_that_waits_replaces_only_what_it_may() {
    let with = |mut report: MotionReport, replaces| {
        report.replaces = replaces;
        report.motion.coarse = replaces == Replaces::Coarse;
        report
    };
    let mut nowhere = motion(1.0);
    nowhere.motion.position = None;
    let coarse = with(motion(1.0), Replaces::Coarse);
    // What is there, what comes, whether it replaces a fresh one.
    let cases = [
        (motion(1.0), Replaces::Always, true),
        (motion(1.0), Replaces::Coarse, false),
        (motion(1.0), Replaces::NotFresh, false),
        (motion(1.0), Replaces::Part, false),
        (nowhere, Replaces::Coarse, true),
        (nowhere, Replaces::NotFresh, false),
        (nowhere, Replaces::Part, true),
        (coarse, Replaces::Coarse, true),
        (coarse, Replaces::NotFresh, false),
        (motion(2.0), Replaces::Part, true),
    ];
    for (held, replaces, expected) in cases {
        for (time, expected) in [(61, expected), (62, true)] {
            let mut store = store();
            store.apply_target(secs(1), SHIP, &first(), moves(held));
            store.apply_target(
                secs(time),
                SHIP,
                &first(),
                moves(with(motion(2.0), replaces)),
            );
            let snapshot = at(&mut store, time);
            let target = snapshot.target(SHIP).expect("the ship");
            let received = target.motion(secs(time)).expect("a motion").group.received;
            let taken = received == secs(time);
            assert_eq!(taken, expected, "{held:?} {replaces:?} at {time}");
            assert_eq!(target.last_heard(), secs(time));
            assert_eq!(store.ignored(), 0);
        }
    }
}

// Criterion 6: the same snapshot, asked at different times.
#[test]
fn a_motion_is_fresh_until_its_own_limit() {
    let mut store = store();
    let mut slow = motion(1.0);
    slow.motion.fresh_for = Duration::from_secs(540);
    store.apply_target(secs(100), SHIP, &first(), moves(motion(1.0)));
    store.apply_target(secs(100), SHIP + 1, &first(), moves(slow));
    let snapshot = at(&mut store, 100);
    for (mmsi, limit) in [(SHIP, 60), (SHIP + 1, 540)] {
        let target = snapshot.target(mmsi).expect("a target");
        let limit = secs(100 + limit);
        let at_limit = target.motion(limit).expect("a motion");
        assert_eq!(at_limit.freshness, Freshness::Fresh);
        assert_eq!(at_limit.age, limit.since(secs(100)));
        let after = limit.plus(Duration::from_nanos(1));
        assert_eq!(
            target.motion(after).expect("a motion").freshness,
            Freshness::Stale
        );
    }
    // From the future of the reader: up to the store's limit, 10 s, it is only a clock.
    let target = snapshot.target(SHIP).expect("a target");
    assert_eq!(
        target.motion(secs(90)).expect("a motion").freshness,
        Freshness::Fresh
    );
    assert_eq!(
        target.motion(secs(89)).expect("a motion").freshness,
        Freshness::Stale
    );
}

// Criterion 7.
#[test]
fn a_target_is_dropped_when_it_is_not_heard_any_more() {
    let status_14 = {
        let mut report = motion(1.0);
        report.motion.status = Some(NavigationStatus::BeaconActive);
        moves(report)
    };
    let short = 20 * MINUTE;
    let cases: [(u32, Vec<TargetReport>, u64); 9] = [
        (SHIP, vec![named("ANNA")], short),
        (SHIP, vec![status_14.clone()], short),
        (MOB, vec![moves(motion(1.0))], DAY),
        (MOB, vec![status_14], DAY),
        (MOB, vec![beacon(BeaconState::Active)], DAY),
        (MOB, vec![beacon(BeaconState::Unknown)], DAY),
        (MOB, vec![beacon(BeaconState::Test)], short),
        // It has been active.
        (
            MOB,
            vec![beacon(BeaconState::Active), beacon(BeaconState::Cancelled)],
            DAY,
        ),
        // Nobody knew, and now it is known to be a test.
        (
            MOB,
            vec![moves(motion(1.0)), beacon(BeaconState::Test)],
            short,
        ),
    ];
    for (mmsi, reports, limit) in cases {
        let mut store = store();
        for report in &reports {
            store.apply_target(secs(100), mmsi, &first(), report.clone());
        }
        assert!(at(&mut store, 100).target(mmsi).is_some());
        let limit = secs(100 + limit);
        store.tick(limit);
        assert!(store.cell().load().target(mmsi).is_some(), "{reports:?}");
        // The publish interval is 50 ms.
        assert!(store.tick(limit.plus(Duration::from_millis(50))));
        assert!(store.cell().load().target(mmsi).is_none(), "{reports:?}");
    }
}

#[test]
fn a_target_that_is_heard_again_is_kept() {
    let mut store = store();
    store.apply_target(secs(0), SHIP, &first(), named("ANNA"));
    // Any message of the sender does, also one that says nothing about it.
    store.apply_target(secs(1000), SHIP, &first(), TargetReport::default());
    assert!(at(&mut store, 2200).target(SHIP).is_some());
    assert!(at(&mut store, 2201).target(SHIP).is_none());
}

// Criterion 8.
#[test]
fn a_full_list_makes_room_for_a_new_target() {
    let mut store = store();
    store.apply_target(secs(0), MOB, &first(), beacon(BeaconState::Active));
    for n in 1..2000 {
        store.apply_target(secs(u64::from(n / 100 + 1)), n, &first(), named("X"));
    }
    // Target 1 is heard again, so 2 is the oldest.
    store.apply_target(secs(30), 1, &first(), named("X"));
    let snapshot = at(&mut store, 30);
    assert_eq!(
        (snapshot.targets().len(), store.replaced_targets()),
        (2000, 0)
    );
    // One that is there needs no room, and one that says nothing gets none.
    store.apply_target(secs(31), 1, &first(), named("Y"));
    store.apply_target(secs(31), 5000, &first(), TargetReport::default());
    assert_eq!(store.replaced_targets(), 0);
    store.apply_target(secs(31), 5000, &first(), named("X"));
    let snapshot = at(&mut store, 31);
    assert_eq!(
        (snapshot.targets().len(), store.replaced_targets()),
        (2000, 1)
    );
    assert!(snapshot.target(2).is_none());
    for mmsi in [1, 3, 5000, MOB] {
        assert!(snapshot.target(mmsi).is_some(), "{mmsi}");
    }
}

#[test]
fn a_beacon_makes_room_when_there_is_nothing_else() {
    let mut store = store();
    for n in 0..2000 {
        store.apply_target(
            secs(u64::from(n)),
            MOB + n,
            &first(),
            beacon(BeaconState::Active),
        );
    }
    store.apply_target(secs(3000), SHIP, &first(), named("ANNA"));
    let snapshot = at(&mut store, 3000);
    assert_eq!(snapshot.targets().len(), 2000);
    assert!(snapshot.target(MOB).is_none() && snapshot.target(SHIP).is_some());
}

// Criterion 9.
#[test]
fn the_target_with_the_own_mmsi_is_marked_for_twenty_minutes() {
    for own_first in [false, true] {
        let mut store = store();
        let own = SourceId::new("nmea0183:own:AIVDO");
        if own_first {
            store.apply_own_mmsi(secs(1), &own, SHIP);
            assert_eq!(at(&mut store, 1).targets().len(), 0, "it makes no target");
        }
        store.apply_target(secs(2), SHIP, &first(), named("ANNA"));
        store.apply_target(secs(2), SHIP + 1, &first(), named("BERTA"));
        store.apply_own_mmsi(secs(3), &own, SHIP);
        // Heard all the time, so that only the mark can go.
        for time in [1100, 1203, 1204] {
            store.tick(secs(time - 1));
            store.apply_target(secs(time), SHIP, &first(), named("ANNA"));
            store.apply_target(secs(time), SHIP + 1, &first(), named("BERTA"));
            let snapshot = at(&mut store, time);
            let marks: Vec<bool> = snapshot.targets().map(Target::is_own).collect();
            assert_eq!(marks, [time <= 1203, false], "{time}");
        }
    }
}

// Criterion 9.
#[test]
fn each_connection_has_one_own_mmsi_and_the_last_counts() {
    let mut store = store();
    for mmsi in [SHIP, SHIP + 1, SHIP + 2, 0, MOB] {
        store.apply_target(secs(1), mmsi, &first(), named("X"));
    }
    let marked = |store: &mut Store, time| -> Vec<u32> {
        let snapshot = at(store, time);
        let marked = snapshot.targets().filter(|target| target.is_own());
        marked.map(Target::mmsi).collect()
    };
    store.apply_own_mmsi(secs(2), &first(), SHIP);
    store.apply_own_mmsi(secs(2), &second(), SHIP + 1);
    assert_eq!(marked(&mut store, 2), [SHIP, SHIP + 1]);
    store.apply_own_mmsi(secs(3), &first(), SHIP + 2);
    assert_eq!(marked(&mut store, 3), [SHIP + 1, SHIP + 2]);
    // Never one of these, and none that came late.
    store.apply_own_mmsi(secs(4), &first(), 0);
    store.apply_own_mmsi(secs(4), &first(), MOB);
    assert_eq!(store.ignored(), 0);
    store.apply_own_mmsi(secs(2), &first(), SHIP);
    assert_eq!(store.ignored(), 1);
    store.apply_own_mmsi(secs(100), &first(), SHIP);
    assert_eq!(store.ignored(), 2, "too far ahead of the store");
    assert_eq!(marked(&mut store, 5), [SHIP + 1, SHIP + 2]);
    // The last one of the same moment counts.
    store.apply_own_mmsi(secs(6), &first(), SHIP);
    store.apply_own_mmsi(secs(6), &first(), SHIP + 2);
    assert_eq!(store.ignored(), 2);
    assert_eq!(marked(&mut store, 6), [SHIP + 1, SHIP + 2]);
}

#[test]
fn own_numbers_of_unknown_connections_are_bounded() {
    let mut store = store();
    for n in 0..100 {
        let source = SourceId::new(&format!("elsewhere{n}"));
        store.apply_target(secs(1), 1000 + n, &first(), named("X"));
        store.apply_own_mmsi(secs(u64::from(n)), &source, 1000 + n);
    }
    let snapshot = at(&mut store, 100);
    let marked: Vec<u32> = snapshot
        .targets()
        .filter(|t| t.is_own())
        .map(Target::mmsi)
        .collect();
    assert_eq!(marked, (1036..1100).collect::<Vec<u32>>());
}

// Criterion 11.
#[test]
fn a_snapshot_never_changes_and_nothing_new_publishes_nothing() {
    let mut store = store();
    store.apply_target(secs(1), SHIP, &first(), moves(motion(1.0)));
    let before = at(&mut store, 1);
    let copy: Vec<Target> = before.targets().cloned().collect();
    assert!(!store.tick(secs(2)), "nothing new");
    store.apply_target(secs(3), SHIP, &first(), moves(motion(2.0)));
    store.apply_own_mmsi(secs(3), &first(), SHIP);
    assert!(store.tick(secs(3)));
    assert_eq!(before.targets().cloned().collect::<Vec<Target>>(), copy);
    assert!(!store.tick(secs(4)));
    // Its own MMSI again changes nothing.
    store.apply_own_mmsi(secs(5), &first(), SHIP);
    assert!(!store.tick(secs(5)));
}

// Criterion 11: values and targets do not copy each other.
#[test]
fn a_target_that_did_not_change_is_shared_between_snapshots() {
    let mut store = store();
    store.apply_target(secs(1), SHIP, &first(), named("ANNA"));
    store.apply_target(secs(1), SHIP + 1, &first(), named("BERTA"));
    let before = at(&mut store, 1);
    store.apply_target(secs(2), SHIP + 1, &first(), named("CLARA"));
    let key = Key::own("navigation.speedOverGround").expect("a path");
    store.apply(secs(2), &key, &first(), Report::good(Value::Number(1.0)));
    let after = at(&mut store, 2);
    let same = |mmsi| {
        let (a, b) = (before.target(mmsi), after.target(mmsi));
        std::ptr::eq(a.expect("a target"), b.expect("a target"))
    };
    assert!(same(SHIP) && !same(SHIP + 1));
}

// Criterion 16.
#[test]
fn a_connection_listed_earlier_keeps_its_motion_for_a_minute() {
    for (time, expected) in [(61, 1.0), (62, 2.0)] {
        let mut store = store();
        let mut long = motion(1.0);
        long.motion.fresh_for = Duration::from_secs(540);
        store.apply_target(secs(1), SHIP, &first(), moves(long));
        store.apply_target(secs(time), SHIP, &second(), moves(motion(2.0)));
        assert_eq!(position(&at(&mut store, time), time), Some(place(expected)));
        assert_eq!(store.ignored(), 0);
    }
    let mut store = store();
    store.apply_target(secs(1), SHIP, &second(), moves(motion(1.0)));
    store.apply_target(secs(2), SHIP, &first(), moves(motion(2.0)));
    assert_eq!(position(&at(&mut store, 2), 2), Some(place(2.0)));
    // A connection that is not listed comes last.
    store.apply_target(
        secs(3),
        SHIP,
        &SourceId::new("elsewhere"),
        moves(motion(3.0)),
    );
    assert_eq!(position(&at(&mut store, 3), 3), Some(place(2.0)));
}

// Criterion 17.
#[test]
fn a_text_that_is_not_recognised_never_clears_a_known_state() {
    use BeaconState::{Active, Cancelled, Off, Test, Unknown};
    let mut store = store();
    for (time, said, expected) in [
        (1, Unknown, Unknown),
        (2, Active, Active),
        (3, Unknown, Active),
        (4, Test, Test),
        (5, Unknown, Test),
        (6, Off, Off),
        (7, Cancelled, Cancelled),
    ] {
        store.apply_target(secs(time), MOB, &first(), beacon(said));
        let snapshot = at(&mut store, time);
        let state = snapshot
            .target(MOB)
            .and_then(Target::beacon)
            .expect("a state");
        assert_eq!(state.value, expected);
    }
}

// Criterion 17.
#[test]
fn a_position_report_with_the_status_of_a_beacon_makes_it_active() {
    let mut report = motion(1.0);
    report.motion.status = Some(NavigationStatus::BeaconActive);
    for (mmsi, expected) in [(MOB, Some(BeaconState::Active)), (SHIP, None)] {
        let mut store = store();
        store.apply_target(secs(1), mmsi, &first(), moves(report));
        let snapshot = at(&mut store, 1);
        let state = snapshot.target(mmsi).and_then(Target::beacon);
        assert_eq!(state.map(|state| state.value), expected);
    }
    // Any other station that says so has no beacon, and makes no target by it.
    let mut store = store();
    store.apply_target(secs(1), SHIP, &first(), beacon(BeaconState::Active));
    assert_eq!(at(&mut store, 1).targets().len(), 0);
}

// Rules, Times.
#[test]
fn a_report_out_of_order_or_from_the_future_is_ignored_and_counted() {
    let mut store = store();
    let all = |latitude, name: &str| TargetReport {
        voyage: Some(Voyage {
            destination: Some(name.into()),
            arrival: Arrival {
                month: None,
                day: None,
                hour: None,
                minute: None,
            },
            draught: None,
        }),
        aid: Some(Aid {
            aid_type: 1,
            off_position: None,
            virtual_aid: None,
            station: None,
            status: None,
        }),
        data: Some(StaticReport {
            data: Static::default(),
            has_call_sign: true,
        }),
        name: Some(Some(name.into())),
        ..moves(motion(latitude))
    };
    store.apply_target(secs(10), SHIP, &first(), all(1.0, "NEW"));
    let before = at(&mut store, 10);
    store.apply_target(secs(9), SHIP, &first(), all(2.0, "OLD"));
    assert_eq!(store.ignored(), 1, "one report, one count");
    store.apply_target(secs(21), SHIP, &first(), all(2.0, "FUTURE"));
    assert_eq!(store.ignored(), 2);
    let after = at(&mut store, 11);
    assert_eq!(before.target(SHIP), after.target(SHIP));
    // A group the target does not have yet is taken, also when it is late.
    store.apply_target(secs(20), SHIP, &first(), all(3.0, "NEXT"));
    assert_eq!(store.ignored(), 2);
    store.apply_target(secs(9), MOB, &first(), named("LATE"));
    store.apply_target(secs(10), MOB, &first(), beacon(BeaconState::Active));
    store.apply_target(secs(9), MOB, &first(), beacon(BeaconState::Off));
    assert_eq!(store.ignored(), 3);
    let snapshot = at(&mut store, 20);
    let state = snapshot
        .target(MOB)
        .and_then(Target::beacon)
        .expect("a state");
    assert_eq!(state.value, BeaconState::Active);
}

// Rules, Times: for each group alone.
#[test]
fn each_group_has_its_own_time_and_the_last_of_one_moment_counts() {
    let nothing = TargetReport::default;
    let voyage = |draught| TargetReport {
        voyage: Some(Voyage {
            destination: None,
            arrival: Arrival {
                month: None,
                day: None,
                hour: None,
                minute: None,
            },
            draught: Some(draught),
        }),
        ..nothing()
    };
    let aid = |aid_type| TargetReport {
        aid: Some(Aid {
            aid_type,
            off_position: None,
            virtual_aid: None,
            station: None,
            status: None,
        }),
        ..nothing()
    };
    let data = |imo| TargetReport {
        data: Some(StaticReport {
            data: Static {
                imo: Some(imo),
                ..Static::default()
            },
            has_call_sign: true,
        }),
        ..nothing()
    };
    // Which of the reports, 1 to 3, the group has now.
    type Group = fn(&Target) -> Option<f64>;
    let cases: [(&str, [TargetReport; 3], Group); 5] = [
        (
            "motion",
            [1.0, 2.0, 3.0].map(|n| moves(motion(n))),
            |target| {
                let position = target.motion(secs(10))?.group.value.position?;
                Some(position.latitude_degrees())
            },
        ),
        ("name", ["1", "2", "3"].map(named), |target| {
            target.name()?.value.as_deref()?.parse().ok()
        }),
        ("data", [1, 2, 3].map(data), |target| {
            target.data()?.value.imo.map(f64::from)
        }),
        ("voyage", [1.0, 2.0, 3.0].map(voyage), |target| {
            target.voyage()?.value.draught
        }),
        ("aid", [1, 2, 3].map(aid), |target| {
            Some(f64::from(target.aid()?.value.aid_type))
        }),
    ];
    for (group, [one, two, three], value) in cases {
        let mut store = store();
        store.apply_target(secs(10), SHIP, &first(), one);
        // Each group alone makes a target.
        let snapshot = at(&mut store, 10);
        assert_eq!(snapshot.target(SHIP).and_then(value), Some(1.0), "{group}");
        store.apply_target(secs(10), SHIP, &first(), two);
        assert_eq!(store.ignored(), 0, "{group}");
        store.apply_target(secs(9), SHIP, &first(), three);
        assert_eq!(store.ignored(), 1, "{group}");
        let snapshot = at(&mut store, 11);
        assert_eq!(snapshot.target(SHIP).and_then(value), Some(2.0), "{group}");
    }
}

fn any_report() -> impl Strategy<Value = TargetReport> {
    let replaces = prop_oneof![
        Just(Replaces::Always),
        Just(Replaces::Coarse),
        Just(Replaces::NotFresh),
        Just(Replaces::Part)
    ];
    let motion = (any::<Option<u8>>(), any::<bool>(), replaces, 0..600u64).prop_map(
        |(latitude, outdated, replaces, limit)| MotionReport {
            motion: Motion {
                position: latitude.map(|n| place(f64::from(n) / 3.0)),
                ..Motion::new(Duration::from_secs(limit))
            },
            outdated,
            second: None,
            replaces,
        },
    );
    (proptest::option::of(motion), any::<bool>(), any::<bool>()).prop_map(
        |(motion, name, active)| TargetReport {
            motion,
            name: name.then_some(None),
            beacon: active.then_some(BeaconState::Active),
            ..TargetReport::default()
        },
    )
}

proptest! {
    // Criterion 12.
    #[test]
    fn never_over_the_limit_and_never_fresh_after_it(
        steps in proptest::collection::vec(
            (any::<u32>(), 0..4000u64, any_report(), any::<bool>(), any::<bool>()),
            1..200,
        ),
        filled in any::<bool>(),
        now in 0..4000u64,
    ) {
        let mut store = store();
        if filled {
            for n in 0..2000 {
                store.apply_target(secs(0), n, &first(), named("X"));
            }
        }
        for (mmsi, time, report, tick, own) in steps {
            let source = if own { first() } else { second() };
            store.apply_target(secs(time), mmsi, &source, report);
            if own {
                store.apply_own_mmsi(secs(time), &source, mmsi);
            }
            if tick {
                store.tick(secs(time));
            }
            let snapshot = store.cell().load();
            prop_assert!(snapshot.targets().len() <= 2000);
            for target in snapshot.targets() {
                prop_assert!(target.first_heard() <= target.last_heard());
                let Some(motion) = target.motion(secs(now)) else { continue };
                let received = motion.group.received;
                let fresh = motion.freshness == Freshness::Fresh;
                let in_time = secs(now).since(received) <= motion.group.value.fresh_for
                    && received <= secs(now + 10);
                prop_assert_eq!(fresh, in_time);
            }
        }
    }
}

// --- SPEC-0076: the own MMSI as a setting ----------------------------------------------------------

/// Which targets are marked as the own vessel.
fn marked(store: &mut Store, seconds: u64) -> Vec<u32> {
    at(store, seconds)
        .targets()
        .filter(|target| target.is_own())
        .map(|target| target.mmsi())
        .collect()
}

// SPEC-0076, criterion 6.
#[test]
fn the_set_own_mmsi_marks_its_target_for_good() {
    let mut store = store();
    store.apply_target(secs(1), SHIP, &first(), named("one"));
    store.set_own_mmsi(Some(SHIP));
    assert_eq!(marked(&mut store, 1), [SHIP]);
    let mut other = store_with_setting(SHIP);
    other.apply_target(secs(2), SHIP, &first(), named("one"));
    assert_eq!(marked(&mut other, 2), [SHIP]);
    // Long after a transponder's report would have been forgotten, and after the target was dropped.
    assert!(marked(&mut other, 3000).is_empty());
    other.apply_target(secs(3000), SHIP, &first(), named("one"));
    assert_eq!(marked(&mut other, 3001), [SHIP]);
}

fn store_with_setting(mmsi: u32) -> Store {
    let mut store = store();
    store.set_own_mmsi(Some(mmsi));
    store
}

// SPEC-0076, criterion 6.
#[test]
fn a_transponder_does_not_change_the_set_own_mmsi() {
    let mut store = store_with_setting(SHIP);
    store.apply_own_mmsi(secs(1), &first(), SHIP + 1);
    store.apply_target(secs(1), SHIP, &first(), named("one"));
    store.apply_target(secs(1), SHIP + 1, &first(), named("two"));
    assert_eq!(marked(&mut store, 1), [SHIP]);
    store.set_own_mmsi(None);
    assert_eq!(marked(&mut store, 2), [SHIP + 1]);
    store.set_own_mmsi(Some(SHIP));
    assert_eq!(marked(&mut store, 3), [SHIP]);
}

// --- SPEC-0077: connections that go, and a new order of preference ----------------------------------

#[test]
fn a_withdrawn_receiver_lets_any_other_move_its_ships_and_others_keep_their_place() {
    let mut store = store();
    store.apply_own_mmsi(secs(1), &first(), SHIP);
    store.apply_target(secs(1), SHIP, &first(), moves(motion(1.0)));
    let snapshot = at(&mut store, 1);
    assert!(snapshot.target(SHIP).expect("the ship").is_own());
    // Another connection goes: the first keeps its ships.
    store.withdraw(&["nmea0183:other:".to_owned()]);
    assert!(at(&mut store, 2).target(SHIP).expect("the ship").is_own());
    store.apply_target(secs(2), SHIP, &second(), moves(motion(2.0)));
    assert_eq!(position(&at(&mut store, 2), 2), Some(place(1.0)));
    store.withdraw(&["nmea0183:own:".to_owned()]);
    let snapshot = at(&mut store, 3);
    assert!(!snapshot.target(SHIP).expect("the ship").is_own());
    store.apply_target(secs(4), SHIP, &second(), moves(motion(3.0)));
    assert_eq!(position(&at(&mut store, 4), 4), Some(place(3.0)));
}

#[test]
fn a_receiver_that_becomes_preferred_keeps_the_ships_it_had_moved() {
    let mut store = store();
    store.apply_target(secs(1), SHIP, &second(), moves(motion(1.0)));
    store.reconfigure(
        Config::new().with_devices(vec!["nmea0183:feed:".into(), "nmea0183:own:".into()]),
    );
    store.apply_target(secs(2), SHIP, &first(), moves(motion(2.0)));
    assert_eq!(position(&at(&mut store, 2), 2), Some(place(1.0)));
}

// SPEC-0079 criteria 4 to 7.

fn says(to: Option<u32>, text: &str) -> TargetReport {
    TargetReport {
        safety: Some(SafetyText {
            to,
            text: text.into(),
        }),
        ..TargetReport::default()
    }
}

fn texts(snapshot: &Snapshot) -> Vec<String> {
    snapshot
        .safety_messages()
        .map(|message| message.text.to_string())
        .collect()
}

#[test]
fn safety_messages_are_kept_once_and_make_no_target() {
    let mut store = store();
    store.apply_target(secs(1), SHIP, &first(), says(None, "NAV WARNING"));
    store.apply_target(secs(5), SHIP, &second(), says(None, "NAV WARNING"));
    store.apply_target(secs(3), SHIP, &first(), says(None, "NAV WARNING"));
    store.apply_target(secs(6), SHIP, &first(), says(Some(MOB), "NAV WARNING"));
    let snapshot = at(&mut store, 7);
    assert_eq!(snapshot.targets().count(), 0);
    let held: Vec<_> = snapshot.safety_messages().cloned().collect();
    assert_eq!(held.len(), 2);
    assert_eq!(
        held[0],
        SafetyMessage {
            from: SHIP,
            to: None,
            text: "NAV WARNING".into(),
            source: second(),
            first_heard: secs(1),
            last_heard: secs(5),
        }
    );
    assert_eq!(held[1].to, Some(MOB));
}

#[test]
fn safety_messages_are_dropped_a_day_after_they_were_last_heard() {
    let mut store = store();
    store.apply_target(secs(10), SHIP, &first(), says(None, "OLD"));
    assert_eq!(texts(&at(&mut store, 10 + DAY)), ["OLD"]);
    assert_eq!(texts(&at(&mut store, 11 + DAY)), Vec::<String>::new());
}

#[test]
fn safety_messages_over_the_limit_drop_the_one_heard_longest_ago() {
    let mut store = store();
    for n in 0..100 {
        store.apply_target(secs(n + 1), SHIP, &first(), says(None, &format!("M{n}")));
    }
    // Heard again, so it is no longer the oldest.
    store.apply_target(secs(200), SHIP, &first(), says(None, "M0"));
    store.apply_target(secs(201), SHIP, &first(), says(None, "NEW"));
    let held = texts(&at(&mut store, 202));
    assert_eq!(held.len(), 100);
    assert!(!held.contains(&"M1".into()));
    assert_eq!(&held[98..], ["M0", "NEW"]);
}

#[test]
fn safety_messages_stay_when_the_sender_is_gone() {
    let mut store = store();
    let mut report = moves(motion(1.0));
    report.safety = says(None, "STAYS").safety;
    store.apply_target(secs(1), SHIP, &first(), report);
    let snapshot = at(&mut store, 2 + 20 * MINUTE);
    assert!(snapshot.target(SHIP).is_none());
    assert_eq!(texts(&snapshot), ["STAYS"]);
}

// SPEC-0079 criteria 8 to 13.

fn part(extent: Extent, more: bool) -> TargetReport {
    TargetReport {
        extent: Some(ExtentReport {
            extent,
            position: Some(place(1.0)),
            more,
        }),
        ..TargetReport::default()
    }
}

fn corner(number: u16, lines: u16) -> Extent {
    Extent::PolygonCorner { number, lines }
}

fn circle(radius: f64) -> Extent {
    Extent::Circle {
        radius: Some(radius),
    }
}

fn line(kind: AidLine) -> Extent {
    Extent::Line {
        kind,
        bearing: Angle::from_degrees(90.0),
        length: None,
    }
}

fn parts(snapshot: &Snapshot, now: u64) -> Vec<Extent> {
    snapshot
        .target(SHIP)
        .expect("the aid")
        .extents(secs(now))
        .map(|group| group.value.extent)
        .collect()
}

#[test]
fn extents_replace_their_own_kind_while_more_follow() {
    let mut store = store();
    for (time, extent) in [
        (1, circle(10.0)),
        (2, corner(1, 4)),
        (3, corner(2, 4)),
        (4, line(AidLine::FromPosition)),
        (5, line(AidLine::SectorSide)),
        (6, circle(20.0)),
        (7, corner(1, 4)),
        (8, line(AidLine::SectorSide)),
    ] {
        store.apply_target(secs(time), SHIP, &first(), part(extent, true));
    }
    assert_eq!(
        parts(&at(&mut store, 9), 9),
        [
            corner(2, 4),
            line(AidLine::FromPosition),
            circle(20.0),
            corner(1, 4),
            line(AidLine::SectorSide),
        ]
    );
    store.apply_target(secs(10), SHIP, &first(), part(circle(5.0), false));
    assert_eq!(parts(&at(&mut store, 11), 11), [circle(5.0)]);
}

#[test]
fn extents_of_a_polygon_with_another_line_count_start_again() {
    let mut store = store();
    store.apply_target(secs(1), SHIP, &first(), part(corner(1, 4), true));
    store.apply_target(secs(2), SHIP, &first(), part(circle(1.0), true));
    store.apply_target(secs(3), SHIP, &first(), part(corner(2, 3), true));
    assert_eq!(parts(&at(&mut store, 4), 4), [circle(1.0), corner(2, 3)]);
}

#[test]
fn extents_are_gone_after_nine_minutes() {
    let mut store = store();
    store.apply_target(secs(10), SHIP, &first(), part(circle(1.0), true));
    store.apply_target(secs(100), SHIP, &first(), part(corner(1, 3), true));
    let snapshot = at(&mut store, 101);
    assert_eq!(parts(&snapshot, 10 + 9 * MINUTE).len(), 2);
    assert_eq!(parts(&snapshot, 11 + 9 * MINUTE), [corner(1, 3)]);
}

#[test]
fn extents_are_bounded_and_an_older_message_changes_nothing() {
    let mut store = store();
    for n in 1..=21 {
        store.apply_target(secs(u64::from(n)), SHIP, &first(), part(corner(n, 9), true));
    }
    let held = parts(&at(&mut store, 22), 22);
    assert_eq!(held.len(), 20);
    assert_eq!(held[0], corner(2, 9));
    store.apply_target(secs(30), SHIP, &first(), part(circle(2.0), true));
    store.apply_target(secs(25), SHIP, &first(), part(circle(1.0), true));
    store.apply_target(secs(25), SHIP, &first(), part(circle(3.0), false));
    let held = parts(&at(&mut store, 31), 31);
    assert!(held.contains(&circle(2.0)));
    assert!(!held.contains(&circle(1.0)));
    assert!(!held.contains(&circle(3.0)));
}

// SPEC-0079 criterion 7: the connection is removed.
#[test]
fn safety_messages_stay_when_the_connection_is_removed() {
    let mut store = store();
    store.apply_target(secs(1), SHIP, &first(), says(None, "STAYS"));
    store.withdraw(&["nmea0183:own:".into()]);
    assert_eq!(texts(&at(&mut store, 2)), ["STAYS"]);
}

// SPEC-0079 criterion 13: an older corner of another polygon.
#[test]
fn extents_of_an_older_polygon_do_not_remove_newer_corners() {
    let mut store = store();
    store.apply_target(secs(30), SHIP, &first(), part(corner(1, 4), true));
    store.apply_target(secs(25), SHIP, &first(), part(corner(2, 3), true));
    assert_eq!(parts(&at(&mut store, 31), 31), [corner(1, 4)]);
}

#[test]
fn extents_of_the_same_time_replace_and_other_kinds_do_not_block_them() {
    let mut store = store();
    store.apply_target(secs(30), SHIP, &first(), part(circle(1.0), true));
    store.apply_target(secs(30), SHIP, &first(), part(circle(2.0), true));
    // Older than the circle, but of another kind: it is taken.
    store.apply_target(secs(25), SHIP, &first(), part(corner(1, 3), true));
    assert_eq!(parts(&at(&mut store, 31), 31), [corner(1, 3), circle(2.0)]);
    assert_eq!(store.ignored(), 0);
    store.apply_target(secs(20), SHIP, &first(), part(circle(3.0), true));
    assert_eq!(store.ignored(), 1);
}

#[test]
fn safety_messages_publish_nothing_new_while_nothing_changes() {
    let mut store = store();
    store.apply_target(secs(1), SHIP, &first(), says(None, "ONCE"));
    let before = at(&mut store, 2).sequence();
    assert_eq!(at(&mut store, 100).sequence(), before);
}

// --- SPEC-0184: the alert for a safety text --------------------------------------------------------

mod safety_alerts {
    use engine_api::{Alert, BeaconState};

    use super::*;
    use crate::alerts::Alerts;
    use crate::targets::raise_safety_text;

    const OWN: u32 = 244_000_001;

    struct Watch {
        store: Store,
        alerts: Alerts,
    }

    impl Watch {
        fn new() -> Self {
            let mut store = Store::new(Config::new());
            store.set_own_mmsi(Some(OWN));
            Self {
                store,
                alerts: Alerts::default(),
            }
        }

        fn said(&mut self, from: u32, to: Option<u32>, text: &str, at: u64) {
            let report = TargetReport {
                safety: Some(SafetyText {
                    to,
                    text: text.into(),
                }),
                ..TargetReport::default()
            };
            self.send(from, report, at);
        }

        fn send(&mut self, from: u32, report: TargetReport, at: u64) {
            let new = self.store.apply_target(secs(at), from, &first(), report);
            if let Some(text) = new {
                raise_safety_text(&mut self.alerts, from, &text, secs(at));
            }
        }

        fn alerts(&self) -> Vec<Alert> {
            self.alerts.cell().load().to_vec()
        }
    }

    // SPEC-0184, criterion 2.
    #[test]
    fn a_new_text_is_one_caution_and_a_repeat_is_nothing() {
        let mut watch = Watch::new();
        watch.said(SHIP, None, "Buoy adrift", 1);
        watch.said(SHIP, None, "Buoy adrift", 2);
        let alerts = watch.alerts();
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].identity.kind, "ais.safety-text");
        assert_eq!(alerts[0].details.text.as_deref(), Some("Buoy adrift"));
        assert_eq!(alerts[0].condition, engine_api::Condition::Ended);
        watch
            .alerts
            .acknowledge(alerts[0].id, "skipper", secs(3))
            .expect("acknowledged");
        assert!(watch.alerts().is_empty());
        watch.said(SHIP, None, "Buoy adrift", 4);
        assert!(watch.alerts().is_empty());
    }

    #[test]
    fn a_new_text_of_the_same_sender_updates_its_alert() {
        let mut watch = Watch::new();
        watch.said(SHIP, None, "one", 1);
        watch.said(SHIP, None, "two", 2);
        let alerts = watch.alerts();
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].details.text.as_deref(), Some("two"));
    }

    // SPEC-0184, criterion 3.
    #[test]
    fn only_broadcasts_and_messages_to_us_raise() {
        let mut watch = Watch::new();
        watch.said(SHIP, Some(SHIP + 1), "to another", 1);
        assert!(watch.alerts().is_empty());
        watch.said(SHIP, Some(OWN), "to us", 2);
        assert_eq!(watch.alerts().len(), 1);
    }

    // SPEC-0184, criterion 4.
    #[test]
    fn the_state_text_of_a_beacon_raises_nothing_here() {
        let mut watch = Watch::new();
        let report = TargetReport {
            beacon: Some(BeaconState::Test),
            safety: Some(SafetyText {
                to: None,
                text: "SART TEST".into(),
            }),
            ..TargetReport::default()
        };
        watch.send(970_000_001, report, 1);
        assert!(watch.alerts().is_empty());
    }
}

// SPEC-0184, criterion 8.
#[test]
fn a_shape_is_gone_nine_minutes_after_its_part() {
    let mut store = store();
    store.apply_target(secs(10), SHIP, &first(), part(circle(1.0), false));
    let snapshot = at(&mut store, 11);
    let aid = snapshot.target(SHIP).expect("the aid");
    assert_eq!(aid.areas(secs(10 + 9 * MINUTE)).len(), 1);
    assert!(aid.areas(secs(11 + 9 * MINUTE)).is_empty());
}
