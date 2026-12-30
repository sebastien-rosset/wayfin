//! Tests for SPEC-0143, criteria 1 to 9.

use engine_api::{
    ActiveCourse, Condition, CoursePoint, CourseRefused, Id, Leg, LegMargins, LegMethod, LegSet,
    Monotonic, Route, RoutePoint, Saved, SteerTo,
};
use geodesy::{Angle, Distance, Position};

use super::*;
use crate::alerts::Alerts;

fn secs(seconds: u64) -> Monotonic {
    Monotonic::from_secs(seconds)
}

fn here(latitude: f64, longitude: f64) -> Position {
    Position::from_degrees(latitude, longitude).expect("a position")
}

/// The position this far from `from` on this bearing.
fn off(from: Position, bearing: f64, metres: f64) -> Position {
    geodesy::geodesic::direct(
        from,
        Angle::from_degrees(bearing),
        Distance::from_metres(metres),
    )
    .expect("a position")
    .end
}

fn fix(position: Position) -> Option<Fix> {
    Some(Fix {
        position,
        speed: None,
        course: None,
        variation: None,
    })
}

fn point(position: Position, name: &str, radius: Option<f64>) -> RoutePoint {
    RoutePoint {
        extras: Default::default(),
        position,
        name: name.to_owned(),
        waypoint: None,
        leg: Leg {
            method: LegMethod::Rhumb,
            arrival_radius: radius,
            cross_track_limit: None,
        },
        margins: None,
    }
}

/// Three points going north then east.
fn route() -> Saved<Route> {
    Saved {
        id: Id::parse(&"a".repeat(32)).expect("an id"),
        revision: 1,
        data: Route {
            profile: None,
            extras: Default::default(),
            name: "Round".to_owned(),
            note: String::new(),
            points: vec![
                point(here(48.0, -4.0), "Start", None),
                point(here(48.1, -4.0), "North", Some(300.0)),
                point(here(48.1, -3.9), "East", None),
            ],
        },
    }
}

fn tick(course: &mut Navigator, alerts: &mut Alerts, at: u64, to: Option<Fix>) -> ActiveCourse {
    course
        .tick(to, DEFAULT_ARRIVAL_RADIUS, alerts, secs(at))
        .expect("a course")
}

/// How many arrival alerts there are that are not over.
fn arrivals(alerts: &Alerts) -> usize {
    alerts
        .cell()
        .load()
        .iter()
        .filter(|a| a.identity.kind == ARRIVAL && a.condition != Condition::Ended)
        .count()
}

/// Going north from the start of the route.
fn following() -> (Navigator, Alerts) {
    let (mut course, mut alerts) = (Navigator::default(), Alerts::default());
    course
        .follow(
            &route(),
            false,
            1,
            Some(here(48.0, -4.0)),
            &mut alerts,
            secs(0),
        )
        .expect("followed");
    (course, alerts)
}

fn close(a: f64, b: f64, within: f64) -> bool {
    (a - b).abs() <= within
}

// Criterion 1.
#[test]
fn a_go_to_gives_the_leg_from_where_the_boat_was() {
    let (mut course, mut alerts) = (Navigator::default(), Alerts::default());
    let start = here(48.0, -4.0);
    let to = here(48.1, -4.0);
    course
        .go_to(
            CoursePoint {
                position: to,
                name: "Mark".to_owned(),
            },
            Some(start),
            &mut alerts,
            secs(0),
        )
        .expect("going");
    // 500 m to the east of the leg, half way along.
    let boat = off(here(48.05, -4.0), 90.0, 500.0);
    let shown = tick(
        &mut course,
        &mut alerts,
        1,
        Some(Fix {
            position: boat,
            speed: Some(5.0),
            course: Some(Angle::from_degrees(0.0)),
            variation: None,
        }),
    );
    assert_eq!(shown.leg_start, start);
    assert_eq!(shown.route, None);
    let values = shown.values.expect("values");
    assert!(close(values.track.degrees(), 0.0, 0.01), "{values:?}");
    assert!(close(values.cross_track, 500.0, 1.0), "{values:?}");
    // The boat is to starboard of the leg.
    assert_eq!(values.steer, Some(SteerTo::Port));
    assert!(close(values.distance, 5_585.0, 30.0), "{values:?}");
    assert!(close(values.bearing.degrees(), 354.8, 0.5), "{values:?}");
    let closing = values.closing_speed.expect("closing");
    assert!(close(closing, 5.0 * 5.2_f64.to_radians().cos(), 0.05));
    let to_go = values.time_to_go.expect("time to go");
    assert!(close(to_go, values.distance / closing, 0.001));
}

#[test]
fn going_away_has_no_time_to_go_and_no_speed_no_closing_speed() {
    let (mut course, mut alerts) = following();
    let away = Some(Fix {
        position: here(48.02, -4.0),
        speed: Some(3.0),
        course: Some(Angle::from_degrees(180.0)),
        variation: None,
    });
    let values = tick(&mut course, &mut alerts, 1, away)
        .values
        .expect("values");
    assert!(close(values.closing_speed.expect("closing"), -3.0, 0.01));
    assert_eq!(values.time_to_go, None);
    assert_eq!(values.steer, None);
    let still = tick(&mut course, &mut alerts, 2, fix(here(48.02, -4.0)));
    assert_eq!(still.values.expect("values").closing_speed, None);
}

// Criterion 2.
#[test]
fn a_great_circle_leg_across_the_antimeridian_has_its_own_track() {
    let mut points = route();
    points.data.points = vec![
        point(here(50.0, 170.0), "", None),
        point(here(50.0, -170.0), "", None),
    ];
    points.data.points[1].leg.method = LegMethod::GreatCircle;
    let (mut course, mut alerts) = (Navigator::default(), Alerts::default());
    course
        .follow(
            &points,
            false,
            1,
            Some(here(50.0, 170.0)),
            &mut alerts,
            secs(0),
        )
        .expect("followed");
    let values = tick(&mut course, &mut alerts, 1, fix(here(50.0, 170.0)))
        .values
        .expect("values");
    // A great circle leaves north of east; a rhumb line would be 90 degrees.
    assert!(values.track.degrees() > 75.0 && values.track.degrees() < 85.0);
    assert!(values.distance < 1_450_000.0);
    assert_eq!(
        values.bearing.degrees().round(),
        values.track.degrees().round()
    );
}

// Criterion 3.
#[test]
fn a_reversed_route_keeps_the_settings_of_each_leg() {
    let (mut course, mut alerts) = (Navigator::default(), Alerts::default());
    course
        .follow(
            &route(),
            true,
            1,
            Some(here(48.1, -3.9)),
            &mut alerts,
            secs(0),
        )
        .expect("followed");
    let shown = tick(&mut course, &mut alerts, 1, fix(here(48.1, -3.9)));
    assert_eq!(shown.destination.name, "North");
    let followed = shown.route.expect("route");
    assert!(followed.reversed);
    assert_eq!((followed.index, followed.points), (1, 3));
    // The leg between North and East kept its default radius, the one between Start and North 300 m.
    let near = off(here(48.1, -4.0), 90.0, 250.0);
    assert_eq!(
        tick(&mut course, &mut alerts, 2, fix(near))
            .destination
            .name,
        "North"
    );
    let shown = tick(&mut course, &mut alerts, 3, fix(off(near, 270.0, 150.0)));
    assert_eq!(shown.destination.name, "Start");
    let near = off(here(48.0, -4.0), 0.0, 250.0);
    assert!(tick(&mut course, &mut alerts, 4, fix(near)).arrived);
}

// SPEC-0203, criterion 14: the set and warnings of a leg are those of the same water followed
// backwards, and are saved with the course.
#[test]
fn the_margins_of_a_leg_are_kept_with_the_course_either_way() {
    let margins = |set| LegMargins {
        set,
        warnings: Vec::new(),
    };
    let mut saved = route();
    saved.data.points[1].margins = Some(margins(LegSet::CloseQuarters));
    saved.data.points[2].margins = Some(margins(LegSet::Passage));
    let kept = |reversed| {
        let (mut course, mut alerts) = (Navigator::default(), Alerts::default());
        course
            .follow(
                &saved,
                reversed,
                1,
                Some(here(48.1, -3.9)),
                &mut alerts,
                secs(0),
            )
            .expect("followed");
        let held = course.saved().expect("a course");
        let mut restored = Navigator::default();
        restored.restore(Some(held.clone()));
        assert_eq!(restored.saved().as_ref(), Some(&held));
        let sets: Vec<_> = held
            .points
            .iter()
            .map(|point| point.margins.as_ref().map(|m| m.set))
            .collect();
        sets
    };
    let (close, passage) = (Some(LegSet::CloseQuarters), Some(LegSet::Passage));
    assert_eq!(kept(false), [None, close, passage]);
    assert_eq!(kept(true), [None, passage, close]);
}

// Criteria 4 and 6.
#[test]
fn arriving_raises_one_alert_and_advances_and_stops_at_the_last_point() {
    let (mut course, mut alerts) = following();
    let north = here(48.1, -4.0);
    let shown = tick(&mut course, &mut alerts, 1, fix(off(north, 180.0, 301.0)));
    assert_eq!(
        (shown.destination.name.as_str(), arrivals(&alerts)),
        ("North", 0)
    );
    let shown = tick(&mut course, &mut alerts, 2, fix(off(north, 180.0, 299.0)));
    assert_eq!(shown.destination.name, "East");
    assert_eq!(shown.leg_start, north);
    assert!(!shown.arrived);
    assert_eq!(arrivals(&alerts), 1);
    let east = here(48.1, -3.9);
    let shown = tick(&mut course, &mut alerts, 3, fix(off(east, 270.0, 100.0)));
    assert!(shown.arrived);
    assert_eq!(shown.destination.name, "East");
    assert_eq!(arrivals(&alerts), 1);
    let before = alerts.cell().load().len();
    tick(&mut course, &mut alerts, 4, fix(off(east, 270.0, 2_000.0)));
    let shown = tick(&mut course, &mut alerts, 5, fix(off(east, 270.0, 50.0)));
    assert!(shown.arrived);
    assert_eq!(alerts.cell().load().len(), before);
    course.stop(&mut alerts, secs(6));
    assert_eq!(arrivals(&alerts), 0);
}

// Criterion 5.
#[test]
fn passing_the_point_wide_arrives_at_the_perpendicular() {
    let (mut course, mut alerts) = following();
    let north = here(48.1, -4.0);
    let wide = off(north, 90.0, 1_000.0);
    let shown = tick(&mut course, &mut alerts, 1, fix(off(wide, 180.0, 50.0)));
    assert_eq!(shown.destination.name, "North");
    let shown = tick(&mut course, &mut alerts, 2, fix(off(wide, 0.0, 50.0)));
    assert_eq!(shown.destination.name, "East");
}

#[test]
fn a_boat_already_past_the_line_when_the_leg_began_does_not_arrive_by_it() {
    let (mut course, mut alerts) = (Navigator::default(), Alerts::default());
    let beyond = off(here(48.1, -4.0), 90.0, 1_000.0);
    course
        .follow(
            &route(),
            false,
            1,
            Some(here(48.0, -4.0)),
            &mut alerts,
            secs(0),
        )
        .expect("followed");
    for t in 1..4 {
        let shown = tick(&mut course, &mut alerts, t, fix(off(beyond, 0.0, 500.0)));
        assert_eq!(shown.destination.name, "North");
    }
    assert_eq!(arrivals(&alerts), 0);
}

// Criterion 7.
#[test]
fn without_a_fresh_position_nothing_is_shown_and_nothing_arrives() {
    let (mut course, mut alerts) = following();
    tick(&mut course, &mut alerts, 1, fix(here(48.05, -4.0)));
    let shown = tick(&mut course, &mut alerts, 2, None);
    assert_eq!(shown.values, None);
    assert_eq!(shown.destination.name, "North");
    assert_eq!(arrivals(&alerts), 0);
}

// Criterion 8.
#[test]
fn an_operation_that_cannot_be_done_changes_nothing() {
    let (mut course, mut alerts) = (Navigator::default(), Alerts::default());
    let to = CoursePoint {
        position: here(48.0, -4.0),
        name: String::new(),
    };
    let at = secs(0);
    assert_eq!(
        course.go_to(to, None, &mut alerts, at),
        Err(CourseRefused::NoPosition)
    );
    let from = Some(here(48.0, -4.0));
    assert_eq!(
        course.follow(&route(), false, 3, from, &mut alerts, at),
        Err(CourseRefused::NoSuchPoint)
    );
    assert_eq!(
        course.step_point(true, from, &mut alerts, at),
        Err(CourseRefused::NotFollowing)
    );
    assert_eq!(
        course.tick(fix(here(48.0, -4.0)), 185.2, &mut alerts, at),
        None
    );

    let (mut course, mut alerts) = following();
    assert_eq!(course.step_point(true, from, &mut alerts, at), Ok(()));
    assert_eq!(
        course.step_point(true, from, &mut alerts, at),
        Err(CourseRefused::NoSuchPoint)
    );
    assert_eq!(course.step_point(false, from, &mut alerts, at), Ok(()));
    assert_eq!(course.step_point(false, from, &mut alerts, at), Ok(()));
    assert_eq!(
        course.step_point(false, from, &mut alerts, at),
        Err(CourseRefused::NoSuchPoint)
    );
}

// Criterion 9.
#[test]
fn an_edit_of_the_saved_route_waits_until_it_is_applied() {
    let (mut course, mut alerts) = following();
    course.saved_revision(&route().id, Some(2));
    let shown = tick(&mut course, &mut alerts, 1, fix(here(48.05, -4.0)));
    assert!(shown.route.expect("route").differs);
    assert_eq!(shown.destination.position, here(48.1, -4.0));
    let mut edited = route();
    edited.revision = 2;
    edited.data.points[1].position = here(48.2, -4.0);
    edited.data.points[1].name = "North".to_owned();
    course
        .apply_changes(&edited, Some(here(48.05, -4.0)), &mut alerts, secs(2))
        .expect("applied");
    let shown = tick(&mut course, &mut alerts, 3, fix(here(48.05, -4.0)));
    assert_eq!(shown.destination.position, here(48.2, -4.0));
    assert!(!shown.route.expect("route").differs);
}

// Criterion 10.
#[test]
fn a_saved_course_comes_back_on_the_same_leg_marked_restored() {
    let (mut course, mut alerts) = following();
    let north = here(48.1, -4.0);
    tick(&mut course, &mut alerts, 1, fix(off(north, 180.0, 100.0)));
    let saved = course.saved().expect("saved");
    assert_eq!((saved.index, saved.points.len()), (2, 3));
    let mut again = Navigator::default();
    again.restore(Some(saved.clone()));
    assert_eq!(again.saved(), Some(saved.clone()));
    let shown = tick(&mut again, &mut alerts, 2, fix(here(48.1, -3.95)));
    assert!(shown.restored);
    assert_eq!(shown.leg_start, north);
    assert_eq!(shown.destination.name, "East");
    again
        .step_point(false, None, &mut alerts, secs(3))
        .expect("stepped");
    assert!(!tick(&mut again, &mut alerts, 4, None).restored);

    let mut outside = saved;
    outside.index = 3;
    again.restore(Some(outside));
    assert_eq!(again.tick(None, 185.2, &mut alerts, secs(5)), None);
}

/// Out to two marks and back to where it started.
fn out_and_back() -> Saved<Route> {
    let mut route = route();
    route.data.points = vec![
        point(here(48.0, -4.0), "Harbour", None),
        point(here(48.1, -4.0), "North", None),
        point(here(48.1, -3.9), "East", None),
        point(here(48.0, -4.0), "Harbour", None),
    ];
    route
}

#[test]
fn applying_changes_keeps_the_point_by_its_number_when_two_are_alike() {
    let (mut course, mut alerts) = (Navigator::default(), Alerts::default());
    let from = Some(here(48.05, -3.95));
    course
        .follow(&out_and_back(), false, 3, from, &mut alerts, secs(0))
        .expect("followed");
    course
        .apply_changes(&out_and_back(), from, &mut alerts, secs(1))
        .expect("applied");
    let shown = tick(&mut course, &mut alerts, 2, fix(here(48.05, -3.95)));
    assert_eq!(shown.route.expect("route").index, 3);
}

// Criterion 3.
#[test]
fn the_cross_track_limit_of_each_leg_is_kept() {
    let mut route = route();
    route.data.points[1].leg.cross_track_limit = Some(100.0);
    let (mut course, mut alerts) = (Navigator::default(), Alerts::default());
    course
        .follow(
            &route,
            true,
            2,
            Some(here(48.1, -3.9)),
            &mut alerts,
            secs(0),
        )
        .expect("followed");
    let saved = course.saved().expect("saved");
    assert_eq!(saved.points[2].leg.cross_track_limit, Some(100.0));
}

#[test]
fn going_back_within_the_radius_is_not_undone_until_the_boat_has_left_it() {
    let (mut course, mut alerts) = following();
    let north = here(48.1, -4.0);
    let near = fix(off(north, 180.0, 100.0));
    assert_eq!(
        tick(&mut course, &mut alerts, 1, near).destination.name,
        "East"
    );
    let at = near.map(|fix| fix.position);
    course
        .step_point(false, at, &mut alerts, secs(2))
        .expect("back");
    assert_eq!(
        tick(&mut course, &mut alerts, 3, near).destination.name,
        "North"
    );
    assert_eq!(arrivals(&alerts), 0);
    tick(&mut course, &mut alerts, 4, fix(off(north, 180.0, 1_000.0)));
    assert_eq!(
        tick(&mut course, &mut alerts, 5, near).destination.name,
        "East"
    );
}

#[test]
fn a_restart_does_not_forget_that_the_boat_was_short_of_the_line() {
    let (mut course, mut alerts) = following();
    let wide = off(here(48.1, -4.0), 90.0, 1_000.0);
    tick(&mut course, &mut alerts, 1, fix(off(wide, 180.0, 50.0)));
    let mut again = Navigator::default();
    again.restore(course.saved());
    let shown = tick(&mut again, &mut alerts, 2, fix(off(wide, 0.0, 50.0)));
    assert_eq!(shown.destination.name, "East");
}

#[test]
fn applying_changes_at_the_last_point_keeps_that_the_boat_arrived() {
    let (mut course, mut alerts) = (Navigator::default(), Alerts::default());
    let from = Some(here(48.1, -4.0));
    course
        .follow(&route(), false, 2, from, &mut alerts, secs(0))
        .expect("followed");
    let east = fix(off(here(48.1, -3.9), 270.0, 50.0));
    assert!(tick(&mut course, &mut alerts, 1, east).arrived);
    let raised = alerts.cell().load().len();
    course
        .apply_changes(&route(), from, &mut alerts, secs(2))
        .expect("applied");
    let beyond = fix(off(here(48.1, -3.9), 90.0, 2_000.0));
    assert!(tick(&mut course, &mut alerts, 3, beyond).arrived);
    assert!(tick(&mut course, &mut alerts, 4, east).arrived);
    assert_eq!(alerts.cell().load().len(), raised);
}

// Criterion 2.
#[test]
fn a_rhumb_line_across_the_antimeridian_goes_the_short_way() {
    let mut route = route();
    route.data.points = vec![
        point(here(50.0, 179.0), "", None),
        point(here(50.0, -179.0), "", None),
    ];
    let (mut course, mut alerts) = (Navigator::default(), Alerts::default());
    let from = here(50.0, 179.0);
    course
        .follow(&route, false, 1, Some(from), &mut alerts, secs(0))
        .expect("followed");
    let values = tick(&mut course, &mut alerts, 1, fix(from))
        .values
        .expect("values");
    assert!(close(values.track.degrees(), 90.0, 0.01), "{values:?}");
    assert!(values.distance < 150_000.0, "{values:?}");
}

// SPEC-0158.

use engine_api::{DateSource, EngineDate};

/// 2026-12-20T12:00:00Z.
const NOON: i64 = 1_797_768_000_000;

fn date(millis: Option<i64>, source: DateSource) -> EngineDate {
    EngineDate {
        millis,
        source,
        computer_ahead: None,
    }
}

fn satellites(millis: i64) -> EngineDate {
    date(Some(millis), DateSource::Satellites)
}

fn unchecked(millis: i64) -> EngineDate {
    date(Some(millis), DateSource::ComputerUnchecked)
}

fn unknown() -> EngineDate {
    date(None, DateSource::Unknown)
}

fn activated(course: &Navigator) -> Option<i64> {
    course
        .saved()
        .expect("saved")
        .route
        .expect("route")
        .activated
}

// Criterion 1.
#[test]
fn a_route_followed_carries_the_date() {
    for source in [
        DateSource::Satellites,
        DateSource::ComputerChecked,
        DateSource::ComputerUnchecked,
    ] {
        let (mut course, mut alerts) = following();
        course.dated(&date(Some(NOON), source), secs(0));
        assert_eq!(activated(&course), Some(NOON));
        let shown = tick(&mut course, &mut alerts, 1, None);
        assert_eq!(shown.route.expect("route").activated, Some(NOON));
    }
}

// Criterion 2.
#[test]
fn what_keeps_the_route_active_keeps_the_time() {
    let (mut course, mut alerts) = following();
    course.dated(&satellites(NOON), secs(0));
    let later = satellites(NOON + 100_000);
    let north = here(48.1, -4.0);
    tick(&mut course, &mut alerts, 100, fix(off(north, 180.0, 100.0)));
    course.dated(&later, secs(100));
    assert_eq!(activated(&course), Some(NOON));
    let from = Some(north);
    course
        .step_point(false, from, &mut alerts, secs(100))
        .expect("back");
    course
        .step_point(true, from, &mut alerts, secs(100))
        .expect("on");
    course
        .apply_changes(&route(), from, &mut alerts, secs(100))
        .expect("applied");
    course.dated(&later, secs(100));
    assert_eq!(activated(&course), Some(NOON));
    // The point the boat is going to has moved.
    let mut edited = route();
    edited.revision = 2;
    edited.data.points[2].position = here(48.2, -3.9);
    course
        .apply_changes(&edited, from, &mut alerts, secs(100))
        .expect("applied");
    course.dated(&later, secs(100));
    assert_eq!(activated(&course), Some(NOON));
}

// Criterion 2, with a time that is not yet confirmed.
#[test]
fn applying_a_moved_point_keeps_that_the_time_waits_for_the_satellites() {
    let (mut course, mut alerts) = following();
    course.dated(&unchecked(NOON), secs(0));
    let mut edited = route();
    edited.data.points[1].position = here(48.2, -4.0);
    course
        .apply_changes(&edited, Some(here(48.0, -4.0)), &mut alerts, secs(5))
        .expect("applied");
    course.dated(&satellites(NOON + 60_000), secs(10));
    assert_eq!(activated(&course), Some(NOON + 50_000));
}

// Criterion 3.
#[test]
fn following_again_is_a_new_activation_and_a_go_to_has_none() {
    let (mut course, mut alerts) = following();
    course.dated(&satellites(NOON), secs(0));
    let from = Some(here(48.0, -4.0));
    course
        .follow(&route(), false, 1, from, &mut alerts, secs(60))
        .expect("followed");
    course.dated(&satellites(NOON + 60_000), secs(60));
    assert_eq!(activated(&course), Some(NOON + 60_000));
    let to = CoursePoint {
        position: here(48.1, -4.0),
        name: String::new(),
    };
    course
        .go_to(to, from, &mut alerts, secs(70))
        .expect("going");
    course.dated(&satellites(NOON + 70_000), secs(70));
    assert_eq!(course.saved().expect("saved").route, None);
}

// Criterion 4.
#[test]
fn a_restored_course_has_the_time_it_was_saved_with() {
    let (mut course, _) = following();
    course.dated(&satellites(NOON), secs(0));
    let saved = course.saved();
    let mut again = Navigator::default();
    again.restore(saved.clone());
    again.dated(&satellites(NOON + 999_000), secs(999));
    assert_eq!(again.saved(), saved);
    assert_eq!(activated(&again), Some(NOON));
}

// Criterion 5.
#[test]
fn an_activation_with_no_date_is_dated_by_the_satellites() {
    let (mut course, _) = following();
    course.dated(&unknown(), secs(0));
    assert_eq!(activated(&course), None);
    // A computer clock that was set since is not the satellites.
    course.dated(&unchecked(NOON), secs(30));
    assert_eq!(activated(&course), None);
    course.dated(&satellites(NOON + 100_000), secs(100));
    assert_eq!(activated(&course), Some(NOON));
}

// Criterion 6.
#[test]
fn an_unchecked_time_is_corrected_when_it_is_more_than_two_seconds_off() {
    for (off_by, corrected) in [
        (3_600_000, true),
        (2_001, true),
        (2_000, false),
        (-2_000, false),
    ] {
        let (mut course, _) = following();
        course.dated(&unchecked(NOON + off_by), secs(0));
        // The computer's clock moving does not move the activation.
        course.dated(&unchecked(NOON + off_by + 90_000), secs(10));
        assert_eq!(activated(&course), Some(NOON + off_by));
        course.dated(&satellites(NOON + 100_000), secs(100));
        let expected = if corrected { NOON } else { NOON + off_by };
        assert_eq!(activated(&course), Some(expected), "{off_by}");
    }
}

// Criterion 7.
#[test]
fn a_time_confirmed_once_stays() {
    for first in [DateSource::Satellites, DateSource::ComputerChecked] {
        let (mut course, _) = following();
        course.dated(&date(Some(NOON), first), secs(0));
        course.dated(&satellites(NOON + 500_000), secs(100));
        assert_eq!(activated(&course), Some(NOON));
    }
}

// Criterion 8.
#[test]
fn after_a_restart_nothing_is_corrected() {
    for before in [unknown(), unchecked(NOON + 3_600_000)] {
        let (mut course, _) = following();
        course.dated(&before, secs(0));
        let mut again = Navigator::default();
        again.restore(course.saved());
        again.dated(&satellites(NOON), secs(100));
        assert_eq!(activated(&again), before.millis);
    }
}

mod magnetic;

mod off_course;
