//! Tests for SPEC-0069, criteria 1 and 8: which field of which sentence says what about the course.

use std::time::Duration;

use engine_api::Monotonic;
use engine_api::{Destination, Part, ReceivedCourse};
use geodesy::{Angle, Position};
use navcore::store::Config;
use navcore::store::Store;

use super::memory::Memory;
use super::*;
use crate::n2k::typed::{
    BearingMode, CrossTrackError as N2kError, DataMode, DirectionReference, NavigationData, Typed,
    UtcStamp,
};
use crate::n2k::typed::{RouteInformation, RouteWaypoint};
use crate::nmea0183::checksum;
use crate::nmea0183::parse::parse;

const RMB: &str = "GPRMB,A,0.30,R,WPT0,WPT1,4807.04,N,12217.34,W,2.5,075.0,3.2,V,A";
const APB: &str = "GPAPB,A,A,0.25,L,N,V,A,087.5,T,WPT1,090.0,M,092.0,T";
const BWC: &str = "GPBWC,123519,4807.04,N,12217.34,W,045.0,T,052.0,M,12.5,N,WPT1,A";
const BWR: &str = "GPBWR,123519,4807.04,N,12217.34,W,045.0,T,052.0,M,12.5,N,WPT1,A";
const XTE: &str = "GPXTE,A,A,0.15,R,N,A";
const BOD: &str = "GPBOD,085.0,T,092.5,M,WPT1,WPT0";
const WCV: &str = "GPWCV,4.2,N,WPT1,A";
const ZTG: &str = "GPZTG,123519,014530,WPT1";
const AAM: &str = "GPAAM,A,V,0.05,N,WPT1";
const WFM: &str = "GPWFM,A";
const APA: &str = "GPAPA,A,A,0.10,R,N,V,V,011,M,DEST";
const HSC: &str = "GPHSC,40.0,T,39.0,M";

const NM: f64 = 1852.0;
const KN: f64 = NM / 3600.0;

fn said(body: &str) -> Option<(SourceId, CourseReport)> {
    let sentence = parse(&format!("${body}*{:02X}", checksum(body)));
    statement(
        &sentence.expect("the example parses"),
        &Origin::new("plotter"),
    )
}

fn says(body: &str) -> Option<CourseSays> {
    said(body).expect("a statement").1.says
}

/// The course after these sentences, one each millisecond.
fn course(bodies: &[&str]) -> Option<ReceivedCourse> {
    let mut store = Store::new(Config::new());
    for (time, body) in (0..).zip(bodies) {
        let (sender, statement) = said(body).expect("a statement");
        store.apply_course(Monotonic::from_millis(time), &sender, statement);
    }
    let now = Monotonic::from_secs(1);
    store.tick(now);
    store.cell().load().received_course(now)
}

fn value<T>(part: Option<Part<T>>) -> Option<T> {
    part.map(|part| part.value)
}

fn degrees(angle: Option<Angle>) -> Option<f64> {
    angle.map(|angle| (angle.degrees() * 1e6).round() / 1e6)
}

fn close(value: Option<f64>, expected: f64) -> bool {
    value.is_some_and(|value| (value - expected).abs() < 1e-6)
}

#[test]
fn the_sender_is_the_connection_and_the_talker() {
    let (sender, statement) = said(RMB).expect("a statement");
    assert_eq!(sender, SourceId::new("nmea0183:plotter:GP"));
    assert_eq!(statement.source, SourceId::new("nmea0183:plotter:GPRMB"));
}

// Criterion 1.
#[test]
fn an_rmb_alone() {
    let course = course(&[RMB]).expect("a course");
    let position = Position::from_degrees(48.0 + 7.04 / 60.0, -(122.0 + 17.34 / 60.0));
    let destination = course.destination.expect("a destination");
    assert_eq!(destination.value.name.as_deref(), Some("WPT1"));
    let found = destination.value.position.expect("a position");
    let position = position.expect("a position");
    assert!((found.latitude_degrees() - position.latitude_degrees()).abs() < 1e-9);
    assert!((found.longitude_degrees() - position.longitude_degrees()).abs() < 1e-9);
    assert_eq!(value(course.origin).as_deref(), Some("WPT0"));
    let range = value(course.range).expect("a range");
    assert!(close(range.distance, 2.5 * NM));
    assert_eq!(degrees(range.bearing_true), Some(75.0));
    assert_eq!(
        (range.bearing_magnetic, range.method),
        (None, Method::NotStated)
    );
    let error = value(course.cross_track_error).expect("an error");
    // Steer right: negative.
    assert!(close(error.signed(), -0.3 * NM));
    assert!(close(value(course.closing_speed), 3.2 * KN));
    let arrived = value(course.arrived).expect("an arrival");
    assert_eq!(
        (arrived.circle, arrived.perpendicular, arrived.either),
        (None, None, Some(false))
    );
    assert_eq!(
        (course.track, course.time_to_go, course.heading_to_steer),
        (None, None, None)
    );
    assert_eq!((course.arrival_radius, course.follows_route), (None, None));
}

// Criterion 1.
#[test]
fn an_apb_alone() {
    let course = course(&[APB]).expect("a course");
    let destination = value(course.destination).expect("a destination");
    let expected = Destination {
        name: Some("WPT1".into()),
        position: None,
    };
    assert_eq!(destination, expected);
    let range = value(course.range).expect("a range");
    assert_eq!((range.distance, range.bearing_true), (None, None));
    assert_eq!(degrees(range.bearing_magnetic), Some(90.0));
    let error = value(course.cross_track_error).expect("an error");
    assert!(close(error.signed(), 0.25 * NM));
    let track = value(course.track).expect("a track");
    assert_eq!(
        (degrees(track.from_true), track.from_magnetic),
        (Some(87.5), None)
    );
    let heading = value(course.heading_to_steer).expect("a heading");
    assert_eq!(
        (degrees(heading.from_true), heading.from_magnetic),
        (Some(92.0), None)
    );
    let arrived = value(course.arrived).expect("an arrival");
    assert_eq!(
        (arrived.circle, arrived.perpendicular, arrived.either),
        (Some(false), Some(true), None)
    );
    assert_eq!(
        (course.origin, course.closing_speed, course.time_to_go),
        (None, None, None)
    );
    assert_eq!((course.arrival_radius, course.follows_route), (None, None));
}

// Criteria 1 and 9.
#[test]
fn a_bwc_or_a_bwr_alone() {
    for (body, method) in [(BWC, Method::GreatCircle), (BWR, Method::RhumbLine)] {
        let course = course(&[body]).expect("a course");
        let destination = value(course.destination).expect("a destination");
        assert_eq!(destination.name.as_deref(), Some("WPT1"));
        assert!(destination.position.is_some());
        let range = value(course.range).expect("a range");
        assert!(close(range.distance, 12.5 * NM));
        let bearings = (degrees(range.bearing_true), degrees(range.bearing_magnetic));
        assert_eq!(bearings, (Some(45.0), Some(52.0)));
        assert_eq!(range.method, method);
        assert_eq!(
            (course.origin, course.cross_track_error, course.track),
            (None, None, None)
        );
        assert_eq!((course.closing_speed, course.arrived), (None, None));
    }
    let bare_rmb = "GPRMB,A,0.30,R,WPT0,WPT1,,,,,,,,V,A";
    let course = course(&[bare_rmb, BWR, BWC]).expect("a course");
    assert_eq!(
        value(course.range).map(|r| r.method),
        Some(Method::GreatCircle)
    );
    assert_eq!(value(course.destination).and_then(|d| d.position), None);
}

// Criterion 1.
#[test]
fn an_xte_alone_gives_only_its_error() {
    let course = course(&[XTE, WFM]).expect("a course");
    let error = value(course.cross_track_error).expect("an error");
    assert!(close(error.signed(), -0.15 * NM));
    assert_eq!((course.destination, course.follows_route), (None, None));
}

// Criterion 1.
#[test]
fn the_others_add_to_a_leg_and_give_no_course_alone() {
    for body in [BOD, WCV, ZTG, AAM, WFM] {
        assert_eq!(course(&[body]), None, "{body}");
    }
    let nothing = "GPRMB,A,,,,WPT1,,,,,,,,,A";
    let course = course(&[nothing, BOD, WCV, ZTG, AAM, WFM]).expect("a course");
    assert_eq!(value(course.origin).as_deref(), Some("WPT0"));
    let track = value(course.track).expect("a track");
    let both = (degrees(track.from_true), degrees(track.from_magnetic));
    assert_eq!(both, (Some(85.0), Some(92.5)));
    assert!(close(value(course.closing_speed), 4.2 * KN));
    assert!(close(value(course.time_to_go), 6330.0));
    assert!(close(value(course.arrival_radius), 0.05 * NM));
    let arrived = value(course.arrived).expect("an arrival");
    assert_eq!(
        (arrived.circle, arrived.perpendicular),
        (Some(true), Some(false))
    );
    assert_eq!(value(course.follows_route), Some(true));
}

// The table: which sentence is asked first for each part.
#[test]
fn the_order_of_the_table() {
    let order = |part: fn(&CourseSays) -> Option<u8>, bodies: &[&str]| {
        for (expected, body) in (1..).zip(bodies) {
            let says = says(body).expect("a valid one");
            assert_eq!(part(&says), Some(expected), "{body}");
        }
    };
    order(|s| s.leg, &[RMB, APB, BWC, BWR, APA]);
    order(|s| s.origin.as_ref().map(|p| p.0), &[RMB, BOD]);
    order(|s| s.range.map(|p| p.0), &[RMB, BWC, BWR, APB]);
    order(|s| s.cross_track_error.map(|p| p.0), &[RMB, APB, XTE, APA]);
    order(|s| s.track.map(|p| p.0), &[APB, BOD, APA]);
    order(|s| s.closing_speed.map(|p| p.0), &[RMB, WCV]);
    order(|s| s.time_to_go.map(|p| p.0), &[ZTG]);
    order(|s| s.heading_to_steer.map(|p| p.0), &[APB, HSC]);
    order(|s| s.arrived.map(|p| p.0), &[APB, AAM, RMB, APA]);
    order(|s| s.arrival_radius.map(|p| p.0), &[AAM]);
    order(|s| s.follows_route.map(|p| p.0), &[WFM]);
    for body in [XTE, WFM] {
        assert!(!says(body).expect("a valid one").names_destination);
    }
}

// Criterion 6.
#[test]
fn a_void_sentence_or_one_that_is_not_live_says_nothing() {
    for body in [
        RMB.replace("RMB,A", "RMB,V"),
        RMB.replace("V,A", "V,S"),
        APB.replace("APB,A", "APB,V"),
        BWC.replace("WPT1,A", "WPT1,N"),
        BWR.replace("WPT1,A", "WPT1,E"),
        XTE.replace("N,A", "N,M"),
        WCV.replace("WPT1,A", "WPT1,N"),
    ] {
        assert_eq!(says(&body), None, "{body}");
    }
}

#[test]
fn empty_fields_say_nothing() {
    let empty = CourseSays {
        leg: Some(1),
        names_destination: true,
        ..CourseSays::default()
    };
    assert_eq!(says("GPRMB,A,,,,,,,,,,,,,A"), Some(empty));
    let named = CourseSays {
        names_destination: true,
        ..CourseSays::default()
    };
    assert_eq!(says("GPBOD,,T,,M,,"), Some(named.clone()));
    assert_eq!(says("GPAAM,,,,N,"), Some(named.clone()));
    assert_eq!(says("GPZTG,,,"), Some(named));
}

// "Spaces at the ends do not count."
#[test]
fn a_name_has_no_spaces_at_its_ends() {
    let spaced = "GPWCV,4.2,N, WPT1 ,A";
    assert_eq!(
        says(spaced).and_then(|s| s.destination).as_deref(),
        Some("WPT1")
    );
    let blank = "GPWCV,4.2,N,  ,A";
    assert_eq!(says(blank).and_then(|s| s.destination), None);
}

#[test]
fn an_error_with_no_side_has_no_sign() {
    let says = says("GPXTE,A,A,0.15,,N,A").expect("a valid one");
    let (_, error) = says.cross_track_error.expect("an error");
    assert!(close(Some(error.distance), 0.15 * NM));
    assert_eq!(error.signed(), None);
}

// "Where the other sentences go".
#[test]
fn sentences_about_other_waypoints_and_routes_are_not_used() {
    for body in [
        "GPWPL,4807.04,N,12217.34,W,WPT1",
        "GPBWW,085.0,T,092.5,M,WPT1,WPT0",
        "GPWNC,12.5,N,23.1,K,WPT1,WPT0",
        "GPRTE,1,1,c,R1,WPT0,WPT1",
        "HEHDT,274.07,T",
    ] {
        assert_eq!(said(body), None, "{body}");
    }
}

// Criterion 7, with the clock of the test.
#[test]
fn a_course_ends_with_its_sentence() {
    let mut store = Store::new(Config::new());
    let (sender, statement) = said(RMB).expect("a statement");
    store.apply_course(Monotonic::ZERO, &sender, statement);
    store.tick(Monotonic::ZERO);
    let snapshot = store.cell().load();
    let at = |after| snapshot.received_course(Monotonic::ZERO.plus(after));
    assert!(at(Duration::from_secs(5)).is_some());
    assert!(at(Duration::from_millis(5001)).is_none());
}

// ---- NMEA 2000 (SPEC-0085)

fn navigation() -> NavigationData {
    NavigationData {
        sid: Some(1),
        distance_to_waypoint: Some(1852.0),
        bearing_reference: Some(DirectionReference::True),
        perpendicular_crossed: Some(false),
        arrival_circle_entered: Some(true),
        calculation: Some(BearingMode::GreatCircle),
        eta: UtcStamp {
            days: None,
            seconds: None,
        },
        bearing_origin_to_destination: Some(Angle::from_degrees(85.0)),
        bearing_position_to_destination: Some(Angle::from_degrees(45.0)),
        origin_waypoint: Some(1),
        destination_waypoint: Some(2),
        destination: Some(mark()),
        closing_velocity: Some(-1.5),
    }
}

fn error(xte: f64, mode: DataMode, terminated: bool) -> Typed {
    Typed::CrossTrackError(N2kError {
        sid: None,
        mode: Some(mode),
        navigation_terminated: Some(terminated),
        xte: Some(xte),
    })
}

fn mark() -> Position {
    Position::from_degrees(48.0, -122.0).expect("a position")
}

#[test]
fn nmea2000_navigation_data_is_the_leg() {
    let says = says_n2k(&Typed::NavigationData(navigation()))
        .expect("about the course")
        .expect("valid");
    assert!(!says.names_destination);
    assert_eq!(says.destination, None);
    assert_eq!(says.leg, Some(1));
    assert_eq!(says.position, Some(mark()));
    let (_, range) = says.range.expect("a range");
    assert_eq!(range.distance, Some(1852.0));
    assert_eq!(range.bearing_true, Some(Angle::from_degrees(45.0)));
    assert_eq!(range.bearing_magnetic, None);
    assert_eq!(range.method, Method::GreatCircle);
    let (_, track) = says.track.expect("a track");
    assert_eq!(track.from_true, Some(Angle::from_degrees(85.0)));
    assert_eq!(says.closing_speed.map(|(_, v)| v), Some(-1.5));
    let (_, arrived) = says.arrived.expect("arrival");
    assert_eq!(
        (arrived.circle, arrived.perpendicular, arrived.either),
        (Some(true), Some(false), None)
    );
    assert_eq!(says.time_to_go, None);
    assert_eq!(says.cross_track_error, None);
}

#[test]
fn nmea2000_bearings_keep_their_reference_and_need_one() {
    let read = |reference, calculation| {
        let mut n = navigation();
        n.bearing_reference = reference;
        n.calculation = calculation;
        says_n2k(&Typed::NavigationData(n)).flatten().expect("says")
    };
    let magnetic = read(
        Some(DirectionReference::Magnetic),
        Some(BearingMode::Rhumbline),
    );
    let (_, range) = magnetic.range.expect("a range");
    assert_eq!(range.bearing_true, None);
    assert_eq!(range.bearing_magnetic, Some(Angle::from_degrees(45.0)));
    assert_eq!(range.method, Method::RhumbLine);
    let none = read(None, None);
    let (_, range) = none.range.expect("the distance stays");
    assert_eq!((range.bearing_true, range.bearing_magnetic), (None, None));
    assert_eq!(range.method, Method::NotStated);
    assert_eq!(none.track, None);
}

#[test]
fn nmea2000_cross_track_error_says_the_side_to_steer() {
    let says = says_n2k(&error(20.0, DataMode::Autonomous, false))
        .flatten()
        .expect("valid");
    let (_, e) = says.cross_track_error.expect("an error");
    assert_eq!((e.distance, e.steer), (20.0, Some(SteerTo::Port)));
    assert_eq!(says.leg, None);
    let says = says_n2k(&error(-20.0, DataMode::DifferentialEnhanced, false))
        .flatten()
        .expect("valid");
    let (_, e) = says.cross_track_error.expect("an error");
    assert_eq!(e.steer, Some(SteerTo::Starboard));
}

#[test]
fn nmea2000_an_error_that_is_not_live_is_void() {
    for mode in [DataMode::Estimated, DataMode::Manual, DataMode::Simulator] {
        assert_eq!(says_n2k(&error(20.0, mode, false)), Some(None), "{mode:?}");
    }
    assert_eq!(
        says_n2k(&error(20.0, DataMode::Autonomous, true)),
        Some(None)
    );
}

// ---- what is remembered to complete a course (SPEC-0085 criteria 8 and 9)

const SECOND: Duration = Duration::from_secs(1);

fn list(id: u16, name: &str, place: Position) -> Typed {
    Typed::RouteInformation(RouteInformation {
        start_rps: None,
        item_count: Some(1),
        database_id: None,
        route_id: None,
        direction: None,
        supplementary_data: None,
        name: None,
        waypoints: vec![RouteWaypoint {
            id: Some(id),
            name: Some(name.into()),
            position: Some(place),
        }],
    })
}

fn completed(memory: &Memory<u8>, data: &NavigationData, at: Monotonic) -> CourseSays {
    let mut says = CourseSays::default();
    memory.complete(1, data, at, &mut says);
    says
}

#[test]
fn a_destination_is_named_by_its_number_when_the_place_agrees() {
    let mut memory = Memory::default();
    memory.list(1, &list(2, " Alki ", mark()));
    let says = completed(&memory, &navigation(), Monotonic::ZERO);
    assert!(says.names_destination);
    assert_eq!(says.destination.as_deref(), Some("Alki"));
}

#[test]
fn a_destination_has_no_name_when_the_list_may_not_be_about_it() {
    let far = Position::from_degrees(48.01, -122.0).expect("a position");
    for (device, id, place) in [(1, 2, far), (1, 3, mark()), (2, 2, mark())] {
        let mut memory = Memory::default();
        memory.list(device, &list(id, "Alki", place));
        let says = completed(&memory, &navigation(), Monotonic::ZERO);
        assert!(!says.names_destination, "{device} {id}");
        assert_eq!(says.destination, None);
    }
    let mut memory = Memory::default();
    memory.list(1, &list(2, "Alki", mark()));
    memory.forget(1);
    assert_eq!(
        completed(&memory, &navigation(), Monotonic::ZERO).destination,
        None
    );
    memory.list(1, &list(2, "Alki", mark()));
    memory.list(1, &list(2, "", mark()));
    assert_eq!(
        completed(&memory, &navigation(), Monotonic::ZERO).destination,
        None
    );
}

/// A 129284 that arrives 100 s after the fix at noon on day 20 000.
fn arriving() -> (NavigationData, f64) {
    let mut data = navigation();
    data.eta = UtcStamp {
        days: Some(20_000),
        seconds: Some(43_300.0),
    };
    (data, 20_000.0 * 86_400.0 + 43_200.0)
}

#[test]
fn a_time_to_go_counts_from_the_fix_and_since_it_was_received() {
    let (data, noon) = arriving();
    let mut memory = Memory::default();
    assert_eq!(completed(&memory, &data, Monotonic::ZERO).time_to_go, None);
    memory.fix(Some(noon), Monotonic::ZERO);
    let at = |after| completed(&memory, &data, Monotonic::ZERO.plus(after)).time_to_go;
    assert_eq!(at(Duration::ZERO).map(|(_, s)| s), Some(100.0));
    assert_eq!(at(SECOND * 2).map(|(_, s)| s), Some(98.0));
    assert_eq!(at(SECOND * 5).map(|(_, s)| s), Some(95.0));
    assert_eq!(at(SECOND * 6), None);
}

#[test]
fn a_time_to_go_is_not_given_for_an_arrival_that_is_past_or_unknown() {
    let (data, noon) = arriving();
    let mut memory = Memory::default();
    memory.fix(Some(noon + 100.0), Monotonic::ZERO);
    assert_eq!(completed(&memory, &data, Monotonic::ZERO).time_to_go, None);
    memory.fix(Some(noon), Monotonic::ZERO);
    assert_eq!(
        completed(&memory, &navigation(), Monotonic::ZERO).time_to_go,
        None
    );
}

#[test]
fn a_device_keeps_no_more_than_2048_names_and_still_renames_one() {
    let mut memory = Memory::default();
    for id in 100..2148 {
        memory.list(1, &list(id, "Buoy", mark()));
    }
    memory.list(1, &list(2, "One too many", mark()));
    assert_eq!(
        completed(&memory, &navigation(), Monotonic::ZERO).destination,
        None
    );
    let mut data = navigation();
    data.destination_waypoint = Some(100);
    memory.list(1, &list(100, "Alki", mark()));
    let says = completed(&memory, &data, Monotonic::ZERO);
    assert_eq!(says.destination.as_deref(), Some("Alki"));
}

// SPEC-0183, criterion 4: APA as APB, after it; HSC only adds to a leg.
#[test]
fn an_hsc_and_an_apa_add_to_the_received_course() {
    assert!(course(&[HSC]).is_none());
    let alone = course(&[APA, HSC]).expect("a course");
    let steer = value(alone.heading_to_steer).expect("a heading");
    assert_eq!(degrees(steer.from_true), Some(40.0));
    let error = value(alone.cross_track_error).expect("an error");
    assert!(close(Some(error.distance), 0.10 * NM));
    // The APB says the same things and is preferred.
    let both = course(&[APB, APA, HSC]).expect("a course");
    let error = value(both.cross_track_error).expect("an error");
    assert!(close(Some(error.distance), 0.25 * NM));
    let steer = value(both.heading_to_steer).expect("a heading");
    assert_eq!(degrees(steer.from_true), Some(92.0));
}
