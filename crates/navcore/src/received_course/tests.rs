//! Tests for SPEC-0069 (the course another device is steering), through the store. The statements stand
//! for the sentences that the spec names; which field of which sentence goes where is tested in
//! `ingest::mapping::course`.

use engine_api::{Method, SteerTo};
use geodesy::Angle;
use proptest::prelude::*;

use super::*;
use crate::store::{Config, Snapshot, Store};
use engine_api::{Arrived, CrossTrackError, Direction, Position, Range};

const PLOTTER: &str = "nmea0183:plotter:GP";
const TILLER: &str = "nmea0183:tiller:EC";

fn ms(millis: u64) -> Monotonic {
    Monotonic::from_millis(millis)
}

fn store() -> Store {
    let prefixes = ["nmea0183:plotter:", "nmea0183:tiller:"];
    Store::new(Config::new().with_devices(prefixes.map(Into::into).to_vec()))
}

fn error(distance: f64) -> CrossTrackError {
    CrossTrackError {
        distance,
        steer: Some(SteerTo::Port),
    }
}

fn range(distance: f64, method: Method) -> Range {
    Range {
        distance: Some(distance),
        bearing_true: Some(Angle::from_degrees(distance)),
        bearing_magnetic: None,
        method,
    }
}

fn named(name: &str) -> CourseSays {
    CourseSays {
        names_destination: true,
        destination: (!name.is_empty()).then(|| name.into()),
        ..CourseSays::default()
    }
}

/// An RMB, by its name and nothing else.
/// Every part, those that few types of message have too.
fn everything(name: &str) -> CourseSays {
    let direction = Direction {
        from_true: Some(Angle::from_degrees(75.0)),
        from_magnetic: None,
    };
    CourseSays {
        leg: Some(9),
        origin: Some((1, "START".into())),
        track: Some((2, direction)),
        heading_to_steer: Some((1, direction)),
        arrived: Some((
            2,
            Arrived {
                circle: Some(true),
                perpendicular: None,
                either: None,
            },
        )),
        arrival_radius: Some((1, 50.0)),
        ..named(name)
    }
}

fn rmb(name: &str) -> CourseSays {
    CourseSays {
        leg: Some(1),
        ..named(name)
    }
}

fn apb(name: &str) -> CourseSays {
    CourseSays {
        leg: Some(2),
        ..named(name)
    }
}

fn bwc(name: &str) -> CourseSays {
    CourseSays {
        leg: Some(3),
        range: Some((2, range(20.0, Method::GreatCircle))),
        ..named(name)
    }
}

fn wcv(name: &str) -> CourseSays {
    CourseSays {
        closing_speed: Some((2, 3.0)),
        ..named(name)
    }
}

fn ztg(name: &str) -> CourseSays {
    CourseSays {
        time_to_go: Some((1, 600.0)),
        ..named(name)
    }
}

fn xte(distance: f64) -> CourseSays {
    CourseSays {
        cross_track_error: Some((3, error(distance))),
        ..CourseSays::default()
    }
}

fn wfm() -> CourseSays {
    CourseSays {
        follows_route: Some((1, true)),
        ..CourseSays::default()
    }
}

/// Applies a message of this type.
fn tell(store: &mut Store, at: u64, sender: &str, kind: &str, says: impl Into<Option<CourseSays>>) {
    let statement = CourseReport {
        source: SourceId::new(&format!("{sender}{kind}")),
        says: says.into(),
    };
    store.apply_course(ms(at), &SourceId::new(sender), statement);
}

fn at(store: &mut Store, millis: u64) -> Arc<Snapshot> {
    store.tick(ms(millis));
    store.cell().load()
}

fn course(store: &mut Store, millis: u64) -> Option<ReceivedCourse> {
    at(store, millis).received_course(ms(millis))
}

fn name(course: &ReceivedCourse) -> Option<&str> {
    course.destination.as_ref()?.value.name.as_deref()
}

// Criterion 1.
#[test]
fn a_leg_gets_the_parts_of_the_messages_about_its_destination() {
    let mut store = store();
    tell(&mut store, 100, PLOTTER, "RMB", rmb("WPT1"));
    tell(&mut store, 200, PLOTTER, "WCV", wcv("WPT1"));
    tell(&mut store, 300, PLOTTER, "ZTG", ztg("WPT1"));
    tell(&mut store, 400, PLOTTER, "WFM", wfm());
    let course = course(&mut store, 500).expect("a course");
    assert_eq!(course.sender, SourceId::new(PLOTTER));
    assert!(course.selected);
    assert_eq!(name(&course), Some("WPT1"));
    let destination = course.destination.expect("a destination");
    assert_eq!(destination.source, SourceId::new("nmea0183:plotter:GPRMB"));
    assert_eq!(destination.received, ms(100));
    let speed = course.closing_speed.expect("a speed");
    assert_eq!((speed.value, speed.received), (3.0, ms(200)));
    assert_eq!(speed.source, SourceId::new("nmea0183:plotter:GPWCV"));
    assert_eq!(course.time_to_go.map(|part| part.value), Some(600.0));
    assert_eq!(course.follows_route.map(|part| part.value), Some(true));
    assert_eq!(course.cross_track_error, None);
}

// Criterion 1.
#[test]
fn what_says_no_leg_gives_no_course() {
    let mut store = store();
    tell(&mut store, 0, PLOTTER, "WCV", wcv("WPT1"));
    tell(&mut store, 0, PLOTTER, "ZTG", ztg("WPT1"));
    tell(&mut store, 0, PLOTTER, "WFM", wfm());
    // A message that could, and has nothing about a leg.
    let empty = CourseSays {
        closing_speed: Some((1, 1.0)),
        ..rmb("")
    };
    tell(&mut store, 0, PLOTTER, "RMB", empty);
    assert_eq!(course(&mut store, 0), None);
    assert!(at(&mut store, 100).received_courses(ms(100)).is_empty());
}

// Criterion 1.
#[test]
fn an_error_alone_is_a_course_with_only_the_error() {
    let mut store = store();
    tell(&mut store, 0, PLOTTER, "XTE", xte(100.0));
    tell(&mut store, 0, PLOTTER, "WFM", wfm());
    let course = course(&mut store, 0).expect("a course");
    assert_eq!(course.destination, None);
    assert_eq!(course.follows_route, None);
    let found = course.cross_track_error.expect("an error");
    assert_eq!(found.value, error(100.0));
}

#[test]
fn a_position_a_range_or_an_error_is_enough_for_a_leg() {
    let only = |says: CourseSays| CourseSays {
        leg: Some(1),
        names_destination: true,
        ..says
    };
    let position = Position::from_degrees(1.0, 2.0).ok();
    for says in [
        only(CourseSays {
            position,
            ..CourseSays::default()
        }),
        only(CourseSays {
            range: Some((1, range(1.0, Method::NotStated))),
            ..CourseSays::default()
        }),
        only(xte(1.0)),
    ] {
        let mut store = store();
        tell(&mut store, 0, PLOTTER, "RMB", says.clone());
        // Two empty names are not one name.
        tell(&mut store, 0, PLOTTER, "WCV", wcv(""));
        let course = course(&mut store, 0).expect("a course");
        let destination = course.destination.expect("a destination").value;
        assert_eq!(
            (destination.name, destination.position),
            (None, says.position)
        );
        assert_eq!(course.closing_speed, None);
    }
}

// Criterion 2.
#[test]
fn a_message_about_another_waypoint_adds_nothing() {
    let others = [
        ("BWC", bwc("WPT2")),
        ("WCV", wcv("WPT2")),
        ("ZTG", ztg("WPT2")),
        ("BOD", named("WPT2")),
    ];
    for leg_first in [true, false] {
        let mut store = store();
        if leg_first {
            tell(&mut store, 0, PLOTTER, "RMB", rmb("WPT1"));
        }
        for (kind, says) in others.clone() {
            tell(&mut store, 10, PLOTTER, kind, says);
        }
        tell(&mut store, 20, PLOTTER, "RMB", rmb("WPT1"));
        let found = course(&mut store, 20).expect("a course");
        let mut expected = empty_course(SourceId::new(PLOTTER), true);
        expected.destination = Some(Part {
            value: Destination {
                name: Some("WPT1".into()),
                position: None,
            },
            source: SourceId::new("nmea0183:plotter:GPRMB"),
            received: ms(20),
        });
        assert_eq!(found, expected);
    }
}

// Criterion 3.
#[test]
fn nothing_said_about_an_old_leg_stays() {
    let there = |latitude| CourseSays {
        position: Position::from_degrees(latitude, 0.0).ok(),
        ..rmb("WPT1")
    };
    let nameless = CourseSays {
        position: Position::from_degrees(1.0, 0.0).ok(),
        ..rmb("")
    };
    for next in [nameless, there(2.0)] {
        let mut store = store();
        tell(&mut store, 0, PLOTTER, "RMB", there(1.0));
        tell(&mut store, 10, PLOTTER, "WCV", wcv("WPT1"));
        // The same again changes nothing.
        tell(&mut store, 20, PLOTTER, "RMB", there(1.0));
        assert!(
            course(&mut store, 20)
                .expect("a course")
                .closing_speed
                .is_some()
        );
        tell(&mut store, 100, PLOTTER, "RMB", next.clone());
        let course = course(&mut store, 100).expect("a course");
        assert_eq!(course.closing_speed, None);
        let destination = course.destination.expect("a destination").value;
        assert_eq!(
            (destination.name, destination.position),
            (next.destination, next.position)
        );
    }
}

// Criterion 3: a pause or a void message ends a leg too.
#[test]
fn a_leg_that_comes_back_begins_again() {
    for (void, back) in [(true, 1000), (false, 5001)] {
        let mut store = store();
        tell(&mut store, 0, PLOTTER, "RMB", rmb("WPT1"));
        if void {
            tell(&mut store, 500, PLOTTER, "RMB", None);
        }
        tell(&mut store, 600, PLOTTER, "XTE", xte(1.0));
        tell(&mut store, back, PLOTTER, "RMB", rmb("WPT1"));
        let found = course(&mut store, back).expect("a course");
        assert_eq!(found.cross_track_error, None);
        tell(&mut store, back, PLOTTER, "XTE", xte(1.0));
        let found = course(&mut store, back + 50).expect("a course");
        assert!(found.cross_track_error.is_some());
    }
}

// Criterion 4.
#[test]
fn an_error_belongs_to_the_leg_it_was_sent_after() {
    let mut store = store();
    tell(&mut store, 0, PLOTTER, "XTE", xte(100.0));
    tell(&mut store, 0, PLOTTER, "RMB", rmb("WPT1"));
    let found = course(&mut store, 0).expect("a course");
    assert_eq!(found.cross_track_error, None);
    tell(&mut store, 1000, PLOTTER, "XTE", xte(50.0));
    let found = course(&mut store, 1000).expect("a course");
    assert_eq!(
        found.cross_track_error.map(|part| part.value),
        Some(error(50.0))
    );
}

// Criterion 5.
#[test]
fn the_best_message_gives_a_part_whatever_the_order() {
    let mut store = store();
    let with_error = CourseSays {
        cross_track_error: Some((1, error(10.0))),
        ..rmb("WPT1")
    };
    for second in 0..4 {
        tell(
            &mut store,
            second * 1000,
            PLOTTER,
            "RMB",
            with_error.clone(),
        );
        tell(&mut store, second * 1000 + 100, PLOTTER, "XTE", xte(11.0));
        let found = course(&mut store, second * 1000 + 100).expect("a course");
        let found = found.cross_track_error.expect("an error");
        assert_eq!(found.value, error(10.0));
    }
    tell(&mut store, 4000, PLOTTER, "RMB", rmb("WPT1"));
    let found = course(&mut store, 4000).expect("a course");
    assert_eq!(
        found.cross_track_error.map(|part| part.value),
        Some(error(11.0))
    );
}

// Criterion 6.
#[test]
fn a_void_message_replaces_the_last_one_of_its_type() {
    let mut store = store();
    tell(&mut store, 0, PLOTTER, "RMB", rmb("WPT1"));
    tell(&mut store, 0, PLOTTER, "APB", apb("WPT2"));
    assert_eq!(
        name(&course(&mut store, 0).expect("a course")),
        Some("WPT1")
    );
    tell(&mut store, 100, PLOTTER, "RMB", None);
    assert_eq!(
        name(&course(&mut store, 100).expect("a course")),
        Some("WPT2")
    );
    tell(&mut store, 200, PLOTTER, "APB", None);
    assert_eq!(course(&mut store, 200), None);
}

// Criterion 7: also for a reader that asks an old snapshot.
#[test]
fn a_message_counts_for_five_seconds() {
    let mut store = store();
    tell(&mut store, 1000, PLOTTER, "RMB", rmb("WPT1"));
    tell(&mut store, 3000, PLOTTER, "WCV", wcv("WPT1"));
    tell(&mut store, 5000, PLOTTER, "RMB", rmb("WPT1"));
    let snapshot = at(&mut store, 5000);
    let after = |time: Monotonic| snapshot.received_course(time);
    let has_speed = |time| after(time).expect("a course").closing_speed.is_some();
    let instant = Duration::from_nanos(1);
    assert!(has_speed(ms(8000)));
    assert!(!has_speed(ms(8000).plus(instant)));
    assert!(after(ms(10_000)).is_some());
    assert_eq!(after(ms(10_000).plus(instant)), None);
    assert!(snapshot.received_courses(ms(10_001)).is_empty());
}

#[test]
fn a_message_from_too_far_ahead_is_not_fresh() {
    let mut store = store();
    // Before the first tick no time is too far ahead for the store.
    tell(&mut store, 20_000, PLOTTER, "RMB", rmb("WPT1"));
    let snapshot = at(&mut store, 0);
    assert_eq!(snapshot.received_course(ms(9_999)), None);
    let snapshot = at(&mut store, 10_000);
    assert!(snapshot.received_course(ms(10_000)).is_some());
}

// Criterion 8.
#[test]
fn the_side_to_steer_gives_the_sign_of_the_error() {
    let signed = |steer| {
        let distance = 100.0;
        CrossTrackError { distance, steer }.signed()
    };
    assert_eq!(signed(Some(SteerTo::Starboard)), Some(-100.0));
    assert_eq!(signed(Some(SteerTo::Port)), Some(100.0));
    assert_eq!(signed(None), None);
}

// Criterion 9.
#[test]
fn distance_and_bearings_come_from_one_message() {
    let mut store = store();
    tell(&mut store, 0, PLOTTER, "RMB", rmb("WPT1"));
    let bwr = CourseSays {
        leg: Some(4),
        range: Some((3, range(21.0, Method::RhumbLine))),
        ..named("WPT1")
    };
    tell(&mut store, 10, PLOTTER, "BWR", bwr);
    tell(&mut store, 20, PLOTTER, "BWC", bwc("WPT1"));
    let found = course(&mut store, 20).and_then(|course| course.range);
    let found = found.expect("a range");
    assert_eq!(found.value, range(20.0, Method::GreatCircle));
    assert_eq!(found.source, SourceId::new("nmea0183:plotter:GPBWC"));
}

// Criterion 10.
#[test]
fn two_senders_have_two_courses() {
    let mut store = store();
    let pilot = "nmea0183:plotter:AP";
    tell(&mut store, 0, PLOTTER, "RMB", rmb("WPT1"));
    tell(&mut store, 10, pilot, "RMB", rmb("WPT2"));
    tell(&mut store, 20, pilot, "WCV", wcv("WPT1"));
    let snapshot = at(&mut store, 20);
    let all = snapshot.received_courses(ms(20));
    let found: Vec<_> = all
        .iter()
        .map(|course| (course.sender.as_str(), name(course), course.selected))
        .collect();
    let expected = [(PLOTTER, Some("WPT1"), true), (pilot, Some("WPT2"), false)];
    assert_eq!(found, expected);
    assert!(all.iter().all(|course| course.closing_speed.is_none()));
}

// Criterion 11.
#[test]
fn the_first_connection_is_shown_and_shown_again_after_five_seconds() {
    let mut store = store();
    let mut changes = Vec::new();
    for time in (0..=20_000).step_by(100) {
        if time % 1000 == 0 {
            tell(&mut store, time, TILLER, "RMB", rmb("TILLER"));
            // Silent from 3 s to 10 s, and a pause of 3 s at 12 s that nobody sees.
            if (1000..3000).contains(&time) || (time >= 10_000 && !(12_000..15_000).contains(&time))
            {
                tell(&mut store, time, PLOTTER, "RMB", rmb("PLOTTER"));
            }
        }
        store.tick(ms(time));
        for event in store.drain_events() {
            assert_eq!(event.key.path.as_str(), "navigation.courseRhumbline");
            assert_eq!(event.at, ms(time));
            let end = |id: Option<SourceId>| id.map(|id| id.as_str()[9..].to_owned());
            changes.push((time, end(event.from), end(event.to), event.reason));
        }
    }
    let (plotter, tiller) = (Some("plotter:GP".to_owned()), Some("tiller:EC".to_owned()));
    let expected = [
        (0, None, tiller.clone(), ChangeReason::Selected),
        (
            6000,
            tiller.clone(),
            plotter.clone(),
            ChangeReason::Failback,
        ),
        (7100, plotter.clone(), tiller.clone(), ChangeReason::Timeout),
        (15_000, tiller, plotter, ChangeReason::Failback),
    ];
    assert_eq!(changes, expected);
}

#[test]
fn a_sender_that_says_its_course_is_void_is_left_at_once() {
    let mut store = store();
    tell(&mut store, 0, PLOTTER, "RMB", rmb("PLOTTER"));
    tell(&mut store, 0, TILLER, "RMB", rmb("TILLER"));
    store.tick(ms(0));
    store.drain_events();
    tell(&mut store, 100, PLOTTER, "RMB", None);
    assert_eq!(
        name(&course(&mut store, 100).expect("a course")),
        Some("TILLER")
    );
    let event = store.drain_events().pop().expect("an event");
    assert_eq!(event.reason, ChangeReason::NoValidData);
    tell(&mut store, 200, TILLER, "RMB", None);
    assert_eq!(course(&mut store, 200), None);
    let event = store.drain_events().pop().expect("an event");
    assert_eq!((event.to, event.reason), (None, ChangeReason::NoValidData));
}

// "Limit".
#[test]
fn a_silent_sender_is_dropped_and_the_oldest_makes_room() {
    let mut store = store();
    let sender = |n: u64| format!("elsewhere{n}:GP");
    let count = |store: &Store| store.cell().load().courses.senders.len();
    for n in 0..16 {
        tell(&mut store, n, &sender(n), "RMB", rmb("X"));
    }
    tell(&mut store, 16, &sender(0), "RMB", rmb("X"));
    store.tick(ms(16));
    assert_eq!(count(&store), 16);
    tell(&mut store, 17, &sender(16), "RMB", rmb("X"));
    let snapshot = at(&mut store, 100);
    let left: Vec<_> = snapshot.received_courses(ms(100));
    assert_eq!(left.len(), 16);
    assert!(!left.iter().any(|c| c.sender.as_str() == sender(1)));
    // The last was heard at 17 ms.
    store.tick(ms(60_017));
    assert_eq!(count(&store), 1);
    store.tick(ms(60_100));
    assert_eq!(count(&store), 0);
}

#[test]
fn a_late_message_is_ignored_and_counted() {
    let mut store = store();
    tell(&mut store, 1000, PLOTTER, "RMB", rmb("NEW"));
    tell(&mut store, 999, PLOTTER, "RMB", rmb("OLD"));
    store.tick(ms(1000));
    tell(&mut store, 12_000, PLOTTER, "RMB", rmb("AHEAD"));
    assert_eq!(store.ignored(), 2);
    assert_eq!(
        name(&course(&mut store, 1100).expect("a course")),
        Some("NEW")
    );
}

#[test]
fn the_last_message_of_one_moment_counts() {
    let mut store = store();
    tell(&mut store, 1000, PLOTTER, "RMB", rmb("ONE"));
    tell(&mut store, 1000, PLOTTER, "RMB", rmb("TWO"));
    assert_eq!(store.ignored(), 0);
    let course = course(&mut store, 1000).expect("a course");
    assert_eq!(name(&course), Some("TWO"));
}

// Criterion 12.
#[test]
fn the_courses_of_one_connection_are_forgotten_and_no_other() {
    let mut store =
        Store::new(Config::new().with_devices(vec!["one:".into(), "two:".into(), "three:".into()]));
    for sender in ["one:GP", "two:GP", "two:II", "three:GP"] {
        tell(&mut store, 0, sender, "RMB", rmb("X"));
    }
    let senders = |store: &mut Store, millis| -> Vec<String> {
        let courses = at(store, millis).received_courses(ms(millis));
        let senders = courses.iter().map(|course| course.sender.as_str().into());
        senders.collect()
    };
    assert_eq!(senders(&mut store, 0).len(), 4);
    store.forget_courses(1);
    assert_eq!(senders(&mut store, 100), ["one:GP", "three:GP"]);
    store.forget_courses(1);
    assert!(!store.tick(ms(200)), "nothing changed");
}

#[test]
fn nothing_new_publishes_nothing() {
    let mut store = store();
    assert!(!store.tick(ms(0)));
    tell(&mut store, 0, PLOTTER, "RMB", rmb("WPT1"));
    assert!(store.tick(ms(100)));
    assert!(!store.tick(ms(200)));
    // It is not fresh any more: the reader sees that by itself, and the event is news.
    assert!(store.tick(ms(5100)));
    assert!(!store.tick(ms(5200)));
}

fn any_says() -> impl Strategy<Value = Option<CourseSays>> {
    let name = prop::sample::select(vec!["", "A", "B"]);
    (any::<bool>(), 0..8_usize, name).prop_map(|(valid, kind, name)| {
        let says = [
            rmb(name),
            apb(name),
            bwc(name),
            wcv(name),
            ztg(name),
            xte(1.0),
            wfm(),
            everything(name),
        ];
        valid.then(|| says[kind].clone())
    })
}

proptest! {
    // Criterion 13.
    #[test]
    fn every_part_is_fresh_and_there_are_never_too_many_senders(
        steps in prop::collection::vec(
            (0..40_u64, 0..30_u64, 0..20_usize, any_says(), any::<bool>()),
            1..100,
        ),
        later in 0..20_000_u64,
    ) {
        let mut store = store();
        let mut last = 0;
        for (sender, time, kind, says, tick) in steps {
            let time = time * 700;
            tell(&mut store, time, &format!("nmea0183:c{sender}:GP"), &format!("K{kind}"), says);
            if tick {
                store.tick(ms(time));
                last = last.max(time);
            }
            let snapshot = store.cell().load();
            prop_assert!(snapshot.courses.senders.len() <= 16);
            prop_assert!(snapshot.courses.senders.iter().all(|s| s.held.len() <= 16));
            let now = ms(last + later);
            for course in snapshot.received_courses(now) {
                let times = [
                    course.destination.map(|part| part.received),
                    course.range.map(|part| part.received),
                    course.cross_track_error.map(|part| part.received),
                    course.closing_speed.map(|part| part.received),
                    course.time_to_go.map(|part| part.received),
                    course.follows_route.map(|part| part.received),
                    course.origin.map(|part| part.received),
                    course.track.map(|part| part.received),
                    course.heading_to_steer.map(|part| part.received),
                    course.arrived.map(|part| part.received),
                    course.arrival_radius.map(|part| part.received),
                ];
                for received in times.into_iter().flatten() {
                    prop_assert!(now.since(received) <= Duration::from_secs(5));
                    prop_assert!(received <= now.plus(Duration::from_secs(10)));
                }
            }
        }
    }
}

// SPEC-0077: the courses of a connection that goes, and no others, are dropped at once.
#[test]
fn a_withdrawn_connection_takes_its_courses_and_no_others() {
    let mut store = store();
    for (name, waypoint) in [
        ("nmea0183:plotter:GP", "ONE"),
        ("nmea0183:tiller:GP", "TWO"),
    ] {
        let statement = CourseReport {
            source: SourceId::new(&format!("{name}RMB")),
            says: Some(rmb(waypoint)),
        };
        store.apply_course(ms(0), &SourceId::new(name), statement);
    }
    store.tick(ms(0));
    let held = store.cell().load();
    assert_eq!(held.received_courses(ms(0)).len(), 2);
    store.withdraw(&["nmea0183:other:".to_owned()]);
    store.tick(ms(100));
    assert_eq!(store.cell().load().received_courses(ms(100)).len(), 2);
    store.withdraw(&["nmea0183:tiller:".to_owned()]);
    store.tick(ms(200));
    let left = store.cell().load().received_courses(ms(200));
    assert_eq!(left.len(), 1);
    // The one that was not shown is gone too.
    assert_eq!(left[0].sender.as_str(), "nmea0183:plotter:GP");
}

// SPEC-0077, criterion 7.
#[test]
fn a_new_order_of_the_connections_changes_the_course_shown_at_once() {
    let mut store = store();
    for name in ["nmea0183:plotter:GP", "nmea0183:tiller:GP"] {
        let statement = CourseReport {
            source: SourceId::new(&format!("{name}RMB")),
            says: Some(rmb("WPT")),
        };
        store.apply_course(ms(0), &SourceId::new(name), statement);
    }
    store.tick(ms(0));
    store.drain_events();
    let prefixes = ["nmea0183:tiller:", "nmea0183:plotter:"];
    store.reconfigure(Config::new().with_devices(prefixes.map(Into::into).to_vec()));
    store.tick(ms(100));
    let shown = store
        .cell()
        .load()
        .received_course(ms(100))
        .expect("a course");
    assert_eq!(shown.sender.as_str(), "nmea0183:tiller:GP");
    let events = store.drain_events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].reason, ChangeReason::Reconfigured);
}
