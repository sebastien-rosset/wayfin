#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use engine_api::{
    Alert, Condition, Extent, ExtentPart, Group, Kind, Motion, Priority, Quality, SourceId,
    Subject, TargetDetails,
};

use super::*;

const SHIP: u32 = 244_000_001;
/// Metres in a degree of latitude at 45 N.
const NORTH: f64 = 111_132.0;

fn secs(seconds: u64) -> Monotonic {
    Monotonic::from_millis(seconds * 1000)
}

fn north(metres: f64) -> Position {
    Position::from_degrees(45.0 + metres / NORTH, 7.0).unwrap()
}

/// Going north at `speed`, or south when it is negative.
fn own(speed: f64) -> Option<Own> {
    let course = if speed < 0.0 { 180.0 } else { 0.0 };
    Some(Own {
        position: north(0.0),
        speed: Some(speed.abs()),
        course: Some(Angle::from_degrees(course)),
    })
}

/// A target `metres` north, going south at `speed`, heard at `at`.
fn ship(metres: f64, speed: f64, at: u64) -> Target {
    let mut motion = Motion::new(Duration::from_secs(60));
    motion.position = Some(north(metres));
    motion.speed = Some(speed);
    motion.course = Some(Angle::from_degrees(180.0));
    Target {
        mmsi: SHIP,
        kind: Kind::ClassA,
        own: false,
        first_heard: secs(0),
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

#[derive(Default)]
struct Watch {
    assessor: Assessor,
    alerts: Alerts,
}

impl Watch {
    fn at(&mut self, seconds: u64, own: Option<Own>, targets: &[Target]) {
        self.assessor
            .step(own, targets.iter(), &mut self.alerts, secs(seconds));
    }

    fn list(&self) -> Vec<Alert> {
        self.alerts.cell().load().to_vec()
    }

    /// Kinds with their condition, the ones that are not over.
    fn live(&self) -> Vec<(String, Condition)> {
        self.list()
            .iter()
            .filter(|a| a.condition != Condition::Ended)
            .map(|a| (a.identity.kind.to_string(), a.condition))
            .collect()
    }

    fn of(&self, kind: &str) -> Option<Alert> {
        self.list().into_iter().find(|a| a.identity.kind == kind)
    }
}

fn value(alert: &Alert, name: &str) -> f64 {
    let found = alert.details.values.iter().find(|(n, _)| n == name);
    found.expect("a value").1
}

// Criterion 2.
#[test]
fn a_collision_course_is_one_alarm_that_follows_and_ends_after_it_passed() {
    let mut watch = Watch::default();
    watch.at(1, own(5.0), &[ship(4000.0, 5.0, 1)]);
    let alarm = watch.of(CPA).expect("an alarm");
    assert_eq!(alarm.priority, Priority::Alarm);
    assert_eq!(alarm.identity.subject, Subject::Target(SHIP));
    assert_eq!(alarm.identity.origin, ORIGIN);
    assert_eq!(alarm.details.position, Some(north(4000.0)));
    assert!((value(&alarm, "distance") - 4000.0).abs() < 40.0);
    assert!(value(&alarm, "cpa") < 10.0);
    assert!((value(&alarm, "tcpa") - 400.0).abs() < 5.0);
    watch.at(12, own(5.0), &[ship(2000.0, 5.0, 12)]);
    assert_eq!(watch.list().len(), 1);
    assert!((value(&watch.of(CPA).unwrap(), "tcpa") - 200.0).abs() < 5.0);
    // Astern now.
    for t in 13..42 {
        watch.at(t, own(5.0), &[ship(-500.0, 5.0, t)]);
    }
    assert_eq!(watch.live(), [(CPA.to_owned(), Condition::Active)]);
    for t in 42..45 {
        watch.at(t, own(5.0), &[ship(-500.0, 5.0, t)]);
    }
    assert_eq!(watch.live(), []);
}

#[test]
fn too_far_ahead_in_time_or_too_wide_is_nothing() {
    let mut watch = Watch::default();
    // 20 km at 10 m/s is 2000 s.
    watch.at(1, own(5.0), &[ship(20_000.0, 5.0, 1)]);
    let mut wide = ship(4000.0, 5.0, 2);
    let motion = wide.motion.as_mut().unwrap();
    motion.value.position = Some(Position::from_degrees(45.036, 7.02).unwrap());
    watch.at(2, own(5.0), &[wide]);
    assert_eq!(watch.live(), []);
}

// Criterion 3.
#[test]
fn moored_in_a_marina_nothing_is_raised() {
    let mut watch = Watch::default();
    for t in 1..100 {
        watch.at(t, own(0.1), &[ship(20.0, 0.1, t)]);
    }
    assert_eq!(watch.live(), []);
}

// Criterion 4.
#[test]
fn a_vessel_drifting_down_on_the_anchored_boat_is_an_alarm() {
    let mut watch = Watch::default();
    watch.at(1, own(0.0), &[ship(300.0, 0.5, 1)]);
    assert!(watch.of(CPA).is_some());
}

#[test]
fn still_needs_no_course_and_a_mover_without_one_is_not_assessed() {
    let mut watch = Watch::default();
    let anchored = Some(Own {
        position: north(0.0),
        speed: Some(0.1),
        course: None,
    });
    watch.at(1, anchored, &[ship(300.0, 1.0, 1)]);
    assert!(watch.of(CPA).is_some());
    let mut watch = Watch::default();
    let mut blind = ship(300.0, 1.0, 1);
    blind.motion.as_mut().unwrap().value.course = None;
    watch.at(1, own(5.0), &[blind]);
    assert_eq!(watch.live(), []);
}

// Criterion 5.
#[test]
fn a_silent_or_unplaced_danger_is_unknown_and_not_ended() {
    let mut watch = Watch::default();
    watch.at(1, own(5.0), &[ship(4000.0, 5.0, 1)]);
    for t in 62..200 {
        watch.at(t, own(5.0), &[ship(4000.0, 5.0, 1)]);
    }
    assert_eq!(watch.live(), [(CPA.to_owned(), Condition::Unknown)]);
    // Dropped by the store, it stays.
    for t in 200..300 {
        watch.at(t, own(5.0), &[]);
    }
    assert_eq!(watch.live(), [(CPA.to_owned(), Condition::Unknown)]);
}

#[test]
fn without_an_own_position_the_danger_is_unknown_and_returns() {
    let mut watch = Watch::default();
    watch.at(1, own(5.0), &[ship(4000.0, 5.0, 1)]);
    watch.at(2, None, &[ship(4000.0, 5.0, 2)]);
    assert_eq!(watch.live(), [(CPA.to_owned(), Condition::Unknown)]);
    watch.at(3, own(5.0), &[ship(3000.0, 5.0, 3)]);
    assert_eq!(watch.live(), [(CPA.to_owned(), Condition::Active)]);
}

#[test]
fn an_acknowledged_danger_of_a_forgotten_target_ends() {
    let mut watch = Watch::default();
    watch.at(1, own(5.0), &[ship(4000.0, 5.0, 1)]);
    let id = watch.of(CPA).unwrap().id;
    watch.alerts.acknowledge(id, "crew", secs(2)).unwrap();
    watch.at(70, own(5.0), &[ship(4000.0, 5.0, 1)]);
    assert_eq!(watch.live(), [(CPA.to_owned(), Condition::Unknown)]);
    watch.at(71, own(5.0), &[]);
    assert_eq!(watch.list(), []);
}

// Criterion 6.
#[test]
fn a_moving_target_near_that_goes_silent_is_lost_until_heard_again() {
    let mut watch = Watch::default();
    // Passing well clear, so there is no collision alarm.
    let near = ship(-2000.0, 5.0, 1);
    watch.at(1, own(0.0), std::slice::from_ref(&near));
    watch.at(360, own(0.0), std::slice::from_ref(&near));
    assert_eq!(watch.live(), []);
    watch.at(361, own(0.0), std::slice::from_ref(&near));
    let lost = watch.of(LOST).expect("a warning");
    assert_eq!(lost.priority, Priority::Warning);
    assert_eq!(lost.details.position, Some(north(-2000.0)));
    watch.at(400, own(0.0), &[ship(-2000.0, 5.0, 400)]);
    assert_eq!(watch.live(), []);
}

#[test]
fn a_moored_or_far_target_is_not_missed() {
    for quiet in [ship(-2000.0, 0.5, 1), ship(-5000.0, 5.0, 1)] {
        let mut watch = Watch::default();
        watch.at(1, own(0.0), std::slice::from_ref(&quiet));
        watch.at(400, own(0.0), std::slice::from_ref(&quiet));
        assert_eq!(watch.live(), []);
    }
}

// Criterion 7.
#[test]
fn a_target_in_the_ring_raises_and_leaving_it_ends() {
    let mut watch = Watch::default();
    let at = |metres, t| [ship(metres, 0.0, t)];
    watch.at(1, own(0.0), &at(150.0, 1));
    assert_eq!(watch.live(), [], "no radius");
    watch.assessor.set_limits(Limits {
        guard_radius: Some(200.0),
        ..Limits::default()
    });
    watch.at(2, own(0.0), &at(150.0, 2));
    assert_eq!(watch.of(GUARD).unwrap().priority, Priority::Warning);
    for t in 3..32 {
        watch.at(t, own(0.0), &at(300.0, t));
    }
    assert_eq!(watch.live(), [(GUARD.to_owned(), Condition::Active)]);
    for t in 32..35 {
        watch.at(t, own(0.0), &at(300.0, t));
    }
    assert_eq!(watch.live(), []);
}

#[test]
fn turning_the_ring_off_ends_its_warnings() {
    let mut watch = Watch::default();
    watch.assessor.set_limits(Limits {
        guard_radius: Some(200.0),
        ..Limits::default()
    });
    watch.at(1, own(0.0), &[ship(150.0, 0.0, 1)]);
    watch.assessor.set_limits(Limits::default());
    watch.at(2, own(0.0), &[ship(150.0, 0.0, 2)]);
    assert_eq!(watch.live(), []);
}

// Criterion 9, and the own way unknown.
#[test]
fn with_targets_and_no_own_position_or_way_it_says_it_is_not_watching() {
    let no_way = Some(Own {
        position: north(0.0),
        speed: None,
        course: None,
    });
    for blind in [None, no_way] {
        let mut watch = Watch::default();
        watch.at(1, blind, &[ship(4000.0, 5.0, 1)]);
        watch.at(30, blind, &[ship(4000.0, 5.0, 30)]);
        assert_eq!(watch.of(NOT_WATCHING), None);
        watch.at(31, blind, &[ship(4000.0, 5.0, 31)]);
        let caution = watch.of(NOT_WATCHING).expect("said");
        assert_eq!(caution.priority, Priority::Caution);
        assert_eq!(caution.identity.subject, Subject::OwnVessel);
        watch.at(32, own(0.0), &[ship(4000.0, 0.0, 32)]);
        assert_eq!(watch.live(), []);
    }
}

#[test]
fn with_no_targets_nothing_is_said() {
    let mut watch = Watch::default();
    watch.at(1, None, &[]);
    watch.at(100, None, &[]);
    assert_eq!(watch.list(), []);
}

#[test]
fn own_vessel_aids_stations_and_beacons_are_no_collision() {
    let mut own_ship = ship(300.0, 1.0, 1);
    own_ship.own = true;
    let mut watch = Watch::default();
    watch.at(1, own(0.0), &[own_ship]);
    for kind in [
        Kind::AidToNavigation,
        Kind::BaseStation,
        Kind::Distress(engine_api::DistressBeacon::Sart),
    ] {
        let mut other = ship(300.0, 1.0, 1);
        other.kind = kind;
        watch.at(2, own(0.0), &[other]);
    }
    assert_eq!(watch.live(), []);
}

// A report is some time old: where the target is by now is what counts.
#[test]
fn an_old_report_is_carried_on_to_now() {
    let mut watch = Watch::default();
    watch.at(31, own(5.0), &[ship(4000.0, 5.0, 1)]);
    let alarm = watch.of(CPA).expect("an alarm");
    assert!((value(&alarm, "distance") - 3850.0).abs() < 40.0);
}

#[test]
fn a_target_that_turns_out_to_be_own_takes_its_alerts_with_it() {
    let mut watch = Watch::default();
    watch.at(1, own(5.0), &[ship(4000.0, 5.0, 1)]);
    let mut mine = ship(4000.0, 5.0, 2);
    mine.own = true;
    watch.at(2, own(5.0), &[mine]);
    assert_eq!(watch.live(), []);
}

#[test]
fn what_says_nothing_of_its_motion_does_not_stop_it_being_missed() {
    let mut watch = Watch::default();
    watch.at(1, own(0.0), &[ship(-2000.0, 5.0, 1)]);
    // Static data, when the motion is old.
    let mut later = ship(-2000.0, 5.0, 1);
    later.last_heard = secs(200);
    watch.at(200, own(0.0), std::slice::from_ref(&later));
    watch.at(560, own(0.0), std::slice::from_ref(&later));
    assert!(watch.of(LOST).is_some());
}

#[test]
fn turning_the_ring_off_ends_the_warnings_of_forgotten_targets() {
    let mut watch = Watch::default();
    watch.assessor.set_limits(Limits {
        guard_radius: Some(200.0),
        ..Limits::default()
    });
    watch.at(1, own(0.0), &[ship(150.0, 0.0, 1)]);
    watch.at(2, own(0.0), &[]);
    assert!(watch.of(GUARD).is_some());
    watch.assessor.set_limits(Limits::default());
    watch.at(3, own(0.0), &[]);
    assert_eq!(watch.live(), []);
}

#[test]
fn values_follow_every_ten_seconds_also_while_it_clears() {
    let mut watch = Watch::default();
    watch.at(1, own(0.0), &[ship(2000.0, 5.0, 1)]);
    let first = value(&watch.of(CPA).unwrap(), "distance");
    watch.at(2, own(0.0), &[ship(1900.0, 5.0, 2)]);
    assert_eq!(value(&watch.of(CPA).unwrap(), "distance"), first);
    // Past, and going away: still within the 30 s.
    watch.at(12, own(0.0), &[ship(-500.0, 5.0, 12)]);
    assert!((value(&watch.of(CPA).unwrap(), "distance") - 500.0).abs() < 10.0);
}

// SPEC-0108, criterion 14.
#[test]
fn every_assessed_target_has_its_approach_dangerous_or_not() {
    let mut watch = Watch::default();
    // 20 km ahead, 2000 s from the closest approach: no danger.
    watch.at(1, own(5.0), &[ship(20_000.0, 5.0, 1)]);
    assert_eq!(watch.live(), []);
    let approaches = watch.assessor.approaches().load();
    let approach = approaches.get(&SHIP).expect("assessed");
    assert!((approach.distance - 20_000.0).abs() < 100.0);
    assert!(approach.cpa < 50.0);
    assert!((approach.tcpa.expect("closing") - 2000.0).abs() < 20.0);
    assert_eq!(approach.at, secs(1));
    // Alongside at the same speed there is no time to the closest approach.
    watch.at(2, own(-5.0), &[ship(500.0, 5.0, 2)]);
    let approaches = watch.assessor.approaches().load();
    assert_eq!(approaches.get(&SHIP).expect("assessed").tcpa, None);
}

// SPEC-0108, criterion 14.
#[test]
fn what_cannot_be_assessed_has_no_approach() {
    let mut watch = Watch::default();
    watch.at(1, own(5.0), &[ship(4000.0, 5.0, 1)]);
    assert!(watch.assessor.approaches().load().contains_key(&SHIP));
    // No own position.
    watch.at(2, None, &[ship(4000.0, 5.0, 2)]);
    assert!(watch.assessor.approaches().load().is_empty());
    // The target fell silent.
    watch.at(3, own(5.0), &[ship(4000.0, 5.0, 3)]);
    watch.at(300, own(5.0), &[ship(4000.0, 5.0, 3)]);
    assert!(watch.assessor.approaches().load().is_empty());
    // A base station does not move and is no vessel.
    let mut station = ship(4000.0, 0.0, 301);
    station.kind = Kind::BaseStation;
    watch.at(301, own(5.0), &[station]);
    assert!(watch.assessor.approaches().load().is_empty());
}

/// The ship as the transponder's own report would leave it.
fn marked(metres: f64, at: u64) -> Target {
    let mut target = ship(metres, 0.0, at);
    target.own = true;
    target
}

/// Keeps the own position every 10 s from `from` to `to`, at rest, with these targets.
fn still(watch: &mut Watch, from: u64, to: u64, targets: &dyn Fn(u64) -> Vec<Target>) {
    for at in (from..=to).step_by(10) {
        watch.at(at, own(0.0), &targets(at));
    }
}

// SPEC-0108, criterion 15.
#[test]
fn a_marked_target_seen_elsewhere_is_assessed_and_stays_so() {
    let mut watch = Watch::default();
    still(&mut watch, 0, 600, &|_| Vec::new());
    still(&mut watch, 610, 640, &|at| vec![marked(5000.0, at)]);
    assert_eq!(watch.live(), []);
    // It comes down on us: where we are is where it now passes.
    let mut coming = ship(300.0, 1.0, 650);
    coming.own = true;
    watch.at(650, own(0.0), &[coming]);
    assert!(watch.of(CPA).is_some());
}

// SPEC-0108, criterion 16.
#[test]
fn a_marked_target_on_our_trail_or_too_soon_is_ourselves() {
    // Too soon: the trail is not long enough to say.
    let mut watch = Watch::default();
    still(&mut watch, 0, 590, &|at| vec![marked(5000.0, at)]);
    assert_eq!(watch.live(), []);
    // A break starts it again.
    watch.at(700, own(0.0), &[marked(5000.0, 700)]);
    watch.at(710, own(0.0), &[marked(5000.0, 710)]);
    assert_eq!(watch.live(), []);
    // Where we were some minutes ago: a late echo.
    let mut watch = Watch::default();
    for at in (0..=900).step_by(10) {
        let north_by = if at < 300 { 2000.0 } else { 0.0 };
        let mut own = own(0.0);
        if let Some(own) = &mut own {
            own.position = north(north_by);
        }
        let echo = if at < 600 {
            Vec::new()
        } else {
            vec![marked(2000.0, at)]
        };
        watch.at(at, own, &echo);
    }
    assert_eq!(watch.live(), []);
}

// SPEC-0108, criterion 16.
#[test]
fn one_stray_report_is_not_another_ship() {
    let mut watch = Watch::default();
    still(&mut watch, 0, 600, &|_| Vec::new());
    // One report far off, then where we are again.
    still(&mut watch, 610, 610, &|at| vec![marked(5000.0, at)]);
    still(&mut watch, 620, 620, &|at| vec![marked(10.0, at)]);
    still(&mut watch, 630, 640, &|at| vec![marked(5000.0, at)]);
    let mut coming = ship(300.0, 1.0, 650);
    coming.own = true;
    watch.at(650, own(0.0), &[coming]);
    assert_eq!(watch.live(), []);
}

// SPEC-0108, criterion 16.
#[test]
fn a_break_in_our_positions_keeps_where_we_were() {
    let mut watch = Watch::default();
    for at in (0..=600).step_by(10) {
        let mut own = own(0.0);
        if let Some(own) = &mut own {
            own.position = north(2000.0);
        }
        watch.at(at, own, &[]);
    }
    // Two minutes without a position, then 10 of them elsewhere, then an echo of before.
    still(&mut watch, 720, 1330, &|_| Vec::new());
    still(&mut watch, 1340, 1400, &|at| vec![marked(2000.0, at)]);
    assert_eq!(watch.live(), []);
}

/// Whether the marked target is taken for another ship: it comes down on us at `at`.
fn alarms_when_it_comes(watch: &mut Watch, at: u64) -> bool {
    let mut coming = ship(300.0, 1.0, at);
    coming.own = true;
    watch.at(at, own(0.0), &[coming]);
    watch.of(CPA).is_some()
}

// SPEC-0108, criteria 15 and 16: after 10 minutes of places, and not before.
#[test]
fn nothing_is_judged_before_ten_minutes_of_places() {
    for (first, taken) in [(490, false), (600, true)] {
        let mut watch = Watch::default();
        still(&mut watch, 0, first - 10, &|_| Vec::new());
        still(&mut watch, first, first + 40, &|at| {
            vec![marked(5000.0, at)]
        });
        assert_eq!(
            alarms_when_it_comes(&mut watch, first + 50),
            taken,
            "{first}"
        );
    }
}

// SPEC-0108, criterion 16: where we were is us, also when we are now far from there.
#[test]
fn an_echo_from_where_we_were_is_never_taken() {
    let mut watch = Watch::default();
    for at in (0..=900).step_by(10) {
        let mut here = own(0.0);
        if let Some(here) = &mut here {
            here.position = north(if at < 300 { 2000.0 } else { 0.0 });
        }
        let echo = if at < 600 {
            Vec::new()
        } else {
            vec![marked(2000.0, at)]
        };
        watch.at(at, here, &echo);
    }
    assert!(!alarms_when_it_comes(&mut watch, 910));
}

/// The times of the places that are kept after own positions at these times.
fn kept(times: &[u64]) -> (Vec<Monotonic>, Option<Monotonic>) {
    let mut assessor = Assessor::default();
    for &at in times {
        assessor.keep(north(0.0), secs(at));
    }
    let trail = assessor.trail.iter().map(|&(at, _)| at).collect();
    (trail, assessor.unbroken)
}

// SPEC-0108, criterion 16: one place every 10 s.
#[test]
fn a_place_is_kept_every_ten_seconds() {
    let (trail, _) = kept(&[0, 5, 10, 15, 25]);
    assert_eq!(trail, [secs(0), secs(10), secs(25)]);
}

// SPEC-0108, criterion 16: a break of more than 60 s starts the count again.
#[test]
fn a_break_longer_than_a_minute_starts_the_count_again() {
    assert_eq!(kept(&[0, 60]).1, Some(secs(0)));
    assert_eq!(kept(&[0, 70]).1, Some(secs(70)));
    assert_eq!(kept(&[0, 60, 121]).1, Some(secs(121)));
}

// SPEC-0108, criterion 16: places are held for 20 minutes.
#[test]
fn places_older_than_twenty_minutes_go() {
    let every_minute: Vec<u64> = (0..=20).map(|minute| minute * 60).collect();
    assert_eq!(kept(&every_minute).0.first(), Some(&secs(0)));
    let later: Vec<u64> = every_minute.into_iter().chain([1210]).collect();
    assert_eq!(kept(&later).0.first(), Some(&secs(60)));
}

/// An aid that has sent these parts, about the place `metres` north.
fn aid(parts: &[Extent], metres: f64, at: u64) -> Target {
    let mut target = ship(metres, 0.0, at);
    target.kind = Kind::AidToNavigation;
    target.motion = None;
    let extents = parts
        .iter()
        .map(|&extent| Group {
            value: ExtentPart {
                extent,
                position: Some(north(metres)),
            },
            source: SourceId::new("ais"),
            received: secs(at),
            quality: Quality::Good,
        })
        .collect();
    target.details = Arc::new(TargetDetails {
        extents,
        ..TargetDetails::default()
    });
    target
}

fn guarding() -> Watch {
    let mut watch = Watch::default();
    watch.assessor.set_limits(Limits {
        guard_radius: Some(100.0),
        ..Limits::default()
    });
    watch
}

const CIRCLE: Extent = Extent::Circle {
    radius: Some(300.0),
};

// SPEC-0348, criteria 1 and 4.
#[test]
fn the_area_of_an_aid_is_warned_of_while_the_boat_is_in_it() {
    let mut watch = guarding();
    watch.at(1, own(0.0), &[aid(&[CIRCLE], 200.0, 1)]);
    assert_eq!(watch.live(), [(AID_AREA.to_owned(), Condition::Active)]);
    watch.at(3, None, &[aid(&[CIRCLE], 200.0, 3)]);
    assert!(
        watch
            .live()
            .contains(&(AID_AREA.to_owned(), Condition::Unknown))
    );
    // Outside, it ends after half a minute.
    for t in 4..=40 {
        watch.at(t, own(0.0), &[aid(&[CIRCLE], 2000.0, t)]);
    }
    assert!(watch.live().iter().all(|(kind, _)| kind != AID_AREA));
}

// SPEC-0348, criteria 2 and 3.
#[test]
fn only_marked_areas_are_watched_and_only_with_the_guard_zone_on() {
    let swing = Extent::SwingCircle {
        radius: Some(300.0),
    };
    let structure = Extent::Structure {
        radius: Some(300.0),
        height: None,
    };
    let mut watch = guarding();
    watch.at(1, own(0.0), &[aid(&[swing, structure], 200.0, 1)]);
    assert_eq!(watch.live(), []);
    let mut off = Watch::default();
    off.at(1, own(0.0), &[aid(&[CIRCLE], 200.0, 1)]);
    assert_eq!(off.live(), []);
    // Turned off while it is live.
    watch.at(3, own(0.0), &[aid(&[CIRCLE], 200.0, 3)]);
    watch.assessor.set_limits(Limits::default());
    watch.at(5, own(0.0), &[aid(&[CIRCLE], 200.0, 5)]);
    assert_eq!(watch.live(), []);
}
