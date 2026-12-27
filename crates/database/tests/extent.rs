//! SPEC-0163: which waypoints, routes and tracks are in an area.

#![allow(clippy::expect_used, clippy::panic)]

mod common;

use common::{directory, route, waypoint};
use database::library::Library;
use engine_api::{
    Area, Id, Invalid, LegMethod, LibraryChange, LibraryError, LibraryRead, LoggedPoint, Points,
    Track, Within,
};
use geodesy::{Leg, LegKind, Position};
use proptest::prelude::*;

/// 2026-12-27 00:00:00 UTC.
const NOW: i64 = 1_798_329_600_000;

fn open(name: &str) -> Library {
    Library::open(&directory(name)).expect("open")
}

fn area(south: f64, north: f64, west: f64, east: f64) -> Area {
    Area {
        south,
        north,
        west,
        east,
    }
}

const WHOLE: Area = Area {
    south: -90.0,
    north: 90.0,
    west: -180.0,
    east: 180.0,
};

/// A small area about a place.
fn near(latitude: f64, longitude: f64) -> Area {
    area(
        latitude - 0.001,
        latitude + 0.001,
        longitude - 0.001,
        longitude + 0.001,
    )
}

fn point(latitude: f64, longitude: f64, seconds: i64) -> LoggedPoint {
    LoggedPoint {
        position: Position::from_degrees(latitude, longitude).expect("a position"),
        time: Some(NOW + seconds * 1000),
    }
}

/// `count` points going north from `(latitude, longitude)`, 0.01° apart, turning about 100 m east
/// and back every other point.
fn zigzag(latitude: f64, longitude: f64, count: u32) -> Vec<LoggedPoint> {
    (0..count)
        .map(|i| {
            point(
                latitude + f64::from(i) * 0.01,
                longitude + f64::from(i % 2) * 0.001,
                i64::from(i),
            )
        })
        .collect()
}

fn track(segments: Vec<Vec<LoggedPoint>>) -> Track {
    Track {
        name: "Passage".to_owned(),
        segments,
    }
}

/// The ids of what is listed: waypoints, routes, tracks.
fn ids(found: &Within) -> (Vec<Id>, Vec<Id>, Vec<Id>) {
    (
        found.waypoints.iter().map(|w| w.id.clone()).collect(),
        found.routes.iter().map(|r| r.id.clone()).collect(),
        found.tracks.iter().map(|t| t.id.clone()).collect(),
    )
}

fn within(library: &Library, area: Area) -> (Vec<Id>, Vec<Id>, Vec<Id>) {
    ids(&library.within(&area).expect("within"))
}

fn nothing() -> (Vec<Id>, Vec<Id>, Vec<Id>) {
    (Vec::new(), Vec::new(), Vec::new())
}

fn lines(library: &Library, id: &Id, area: Area, tolerance: f64) -> Vec<Vec<LoggedPoint>> {
    library.track_lines(id, &area, tolerance).expect("lines")
}

// Criteria 1 and 2.
#[test]
fn what_is_in_an_area_is_listed_in_the_order_it_was_added() {
    let mut library = open("order");
    let first = library
        .add_waypoint(&waypoint("Z", 10.0, 10.0))
        .expect("waypoint");
    let far = library
        .add_waypoint(&waypoint("Far", 50.0, 50.0))
        .expect("waypoint");
    let second = library
        .add_waypoint(&waypoint("A", 11.0, 11.0))
        .expect("waypoint");
    let plan = library
        .add_route(&route("Plan", &[(9.0, 9.0), (12.0, 12.0)]))
        .expect("route");
    let sail = library
        .add_track(&track(vec![zigzag(10.5, 10.5, 3)]))
        .expect("track");

    let found = library.within(&area(9.5, 11.5, 9.5, 11.5)).expect("within");
    assert_eq!(found.waypoints, vec![first.clone(), second.clone()]);
    assert_eq!(found.routes.len(), 1);
    assert_eq!(
        (
            &found.routes[0].id,
            found.routes[0].revision,
            found.routes[0].name.as_str()
        ),
        (&plan.id, 1, "Plan")
    );
    assert_eq!(found.tracks.len(), 1);
    assert_eq!(
        (
            &found.tracks[0].id,
            found.tracks[0].revision,
            found.tracks[0].name.as_str()
        ),
        (&sail.id, 1, "Passage")
    );
    // The edges are part of the area.
    assert_eq!(
        within(&library, area(50.0, 60.0, 40.0, 50.0)),
        (vec![far.id.clone()], Vec::new(), Vec::new())
    );
    assert_eq!(within(&library, area(20.0, 30.0, 20.0, 30.0)), nothing());
}

// Criteria 1 and 3.
#[test]
fn great_circle_and_rhumb_legs_are_found_where_they_go() {
    let mut library = open("legs");
    let mut arctic = route("Arctic", &[(51.5, -0.1), (35.7, 139.7)]);
    arctic.points[1].leg.method = LegMethod::GreatCircle;
    let arctic = library.add_route(&arctic).expect("route");
    let straight = library
        .add_route(&route("Straight", &[(51.5, -0.1), (35.7, 139.7)]))
        .expect("route");
    assert_eq!(
        within(&library, area(69.0, 72.0, 60.0, 70.0)).1,
        std::slice::from_ref(&arctic.id)
    );
    // The arctic box also holds what is below it, which costs only a little drawing.
    assert_eq!(
        within(&library, area(43.0, 44.0, 69.0, 70.0)).1,
        [arctic.id, straight.id]
    );
}

// Criterion 4.
#[test]
fn both_sides_of_180_are_one_place_and_nothing_is_listed_twice() {
    let mut library = open("antimeridian");
    let plan = library
        .add_route(&route("Over", &[(0.0, 170.0), (0.0, -170.0)]))
        .expect("route");
    let buoy = library
        .add_waypoint(&waypoint("Buoy", 0.0, 180.0))
        .expect("waypoint");
    let sail = library
        .add_track(&track(vec![vec![
            point(0.0, 179.9, 0),
            point(0.0, -179.9, 1),
        ]]))
        .expect("track");
    assert_eq!(
        within(&library, area(-1.0, 1.0, 175.0, -175.0)),
        (
            vec![buoy.id.clone()],
            vec![plan.id.clone()],
            vec![sail.id.clone()]
        )
    );
    assert_eq!(
        within(&library, area(-1.0, 1.0, 172.0, 173.0)).1,
        std::slice::from_ref(&plan.id)
    );
    assert_eq!(
        within(&library, area(-1.0, 1.0, -173.0, -172.0)).1,
        [plan.id]
    );
    assert_eq!(
        within(&library, area(-1.0, 1.0, -180.0, -179.99)).0,
        [buoy.id]
    );
    assert_eq!(within(&library, area(-1.0, 1.0, -10.0, 10.0)), nothing());
    assert_eq!(
        lines(&library, &sail.id, area(-1.0, 1.0, 175.0, -175.0), 0.0).len(),
        1
    );
}

// Criterion 5.
#[test]
fn an_area_inside_a_long_route_but_away_from_it_does_not_list_it() {
    let mut library = open("inside");
    // East along the south, then back west along the north: an empty middle.
    let points: Vec<(f64, f64)> = (0..100)
        .map(|i| (0.0, f64::from(i) * 0.1))
        .chain((0..100).rev().map(|i| (10.0, f64::from(i) * 0.1)))
        .collect();
    let plan = library.add_route(&route("U", &points)).expect("route");
    assert_eq!(within(&library, area(4.0, 6.0, 2.0, 3.0)), nothing());
    for place in [(0.0, 9.9), (10.0, 0.0), (0.0, 6.35), (10.0, 6.35)] {
        assert_eq!(
            within(&library, near(place.0, place.1)).1,
            std::slice::from_ref(&plan.id)
        );
    }
}

// Criterion 6.
#[test]
fn every_change_is_seen_by_the_next_question() {
    let mut library = open("changes");
    let mark = library
        .add_waypoint(&waypoint("Mark", 1.0, 1.0))
        .expect("waypoint");
    let mut plan = route("Plan", &[(1.0, 1.0), (2.0, 2.0)]);
    plan.points[0].waypoint = Some(mark.id.clone());
    let plan = library.add_route(&plan).expect("route");

    // A waypoint moved, its route points staying.
    let mark = library
        .replace_waypoint(&mark.id, 1, &waypoint("Mark", 5.0, 5.0), Points::Keep)
        .expect("replace");
    assert_eq!(
        within(&library, near(5.0, 5.0)).0,
        std::slice::from_ref(&mark.id)
    );
    assert_eq!(
        within(&library, near(1.0, 1.0)),
        (vec![], vec![plan.id.clone()], vec![])
    );

    // Its route points moved with it.
    library
        .replace_waypoint(&mark.id, 2, &waypoint("Mark", 8.0, 8.0), Points::Move)
        .expect("replace");
    assert_eq!(
        within(&library, near(8.0, 8.0)),
        (vec![mark.id.clone()], vec![plan.id.clone()], vec![])
    );
    assert_eq!(within(&library, near(1.0, 1.0)), nothing());

    let revision = library.route(&plan.id).expect("route").revision;
    library
        .replace_route(&plan.id, revision, &route("Plan", &[(-3.0, -3.0)]))
        .expect("replace");
    assert_eq!(
        within(&library, near(-3.0, -3.0)).1,
        std::slice::from_ref(&plan.id)
    );
    assert_eq!(within(&library, near(2.0, 2.0)), nothing());

    // Refused changes leave the boxes as they were.
    assert!(
        library
            .replace_route(&plan.id, 1, &route("P", &[(2.0, 2.0)]))
            .is_err()
    );
    assert!(
        library
            .replace_waypoint(&mark.id, 1, &waypoint("M", 2.0, 2.0), Points::Move)
            .is_err()
    );
    let mut unknown = route("Q", &[(30.0, 30.0), (2.0, 2.0)]);
    unknown.points[1].waypoint = Id::parse(&"a".repeat(32));
    assert!(library.add_route(&unknown).is_err());
    assert_eq!(within(&library, near(2.0, 2.0)), nothing());
    assert_eq!(within(&library, near(30.0, 30.0)), nothing());

    library.delete(&plan.id).expect("delete");
    library.delete(&mark.id).expect("delete");
    assert_eq!(within(&library, WHOLE), nothing());

    let gpx = br#"<?xml version="1.0"?><gpx version="1.1" creator="t" xmlns="http://www.topografix.com/GPX/1/1">
        <wpt lat="20" lon="20"><name>W</name></wpt>
        <rte><name>R</name><rtept lat="21" lon="21"/><rtept lat="22" lon="22"/></rte></gpx>"#;
    library.import(gpx).expect("import");
    assert_eq!(within(&library, near(20.0, 20.0)).0.len(), 1);
    assert_eq!(within(&library, near(22.0, 22.0)).1.len(), 1);

    let sail = library
        .add_track(&track(vec![zigzag(40.0, 0.0, 200)]))
        .expect("track");
    assert_eq!(
        within(&library, near(40.0, 0.0)).2,
        std::slice::from_ref(&sail.id)
    );
    library.rename_track(&sail.id, 1, "Home").expect("rename");
    assert_eq!(
        library.within(&near(40.0, 0.0)).expect("within").tracks[0].name,
        "Home"
    );
    library.delete(&sail.id).expect("delete");
    assert_eq!(within(&library, near(40.0, 0.0)), nothing());
    assert_eq!(
        library.track_lines(&sail.id, &WHOLE, 0.0),
        Err(LibraryError::NotFound(sail.id))
    );
}

// What is deleted or replaced leaves no box behind to be searched.
#[test]
fn no_box_stays_without_its_thing() {
    let data = directory("boxes");
    let mut library = Library::open(&data).expect("open");
    let file = rusqlite::Connection::open(data.join(database::library::FILE)).expect("file");
    let count = |table: &str| -> i64 {
        file.query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
            row.get(0)
        })
        .expect("count")
    };
    let mark = library
        .add_waypoint(&waypoint("Mark", 1.0, 1.0))
        .expect("waypoint");
    let plan = library
        .add_route(&route("Plan", &[(0.0, 170.0), (1.0, -170.0)]))
        .expect("route");
    let sail = library
        .add_track(&track(vec![zigzag(2.0, 2.0, 100)]))
        .expect("track");
    // One, two for the leg over 180, and two chunks.
    assert_eq!((count("extent"), count("extent_box")), (5, 5));
    library
        .replace_route(&plan.id, 1, &route("Plan", &[(3.0, 3.0)]))
        .expect("replace");
    assert_eq!((count("extent"), count("extent_box")), (4, 4));
    for id in [&mark.id, &plan.id, &sail.id] {
        library.delete(id).expect("delete");
    }
    assert_eq!((count("extent"), count("extent_box")), (0, 0));
}

// Criterion 6: a change that fails after it has begun on the boxes leaves them as they were.
#[test]
fn a_change_cut_short_leaves_the_boxes_as_they_were() {
    let data = directory("cut");
    let mut library = Library::open(&data).expect("open");
    let plan = library
        .add_route(&route("Plan", &[(1.0, 1.0)]))
        .expect("route");
    library.log_point(&point(2.0, 2.0, 0), false).expect("log");
    let file = rusqlite::Connection::open(data.join(database::library::FILE)).expect("file");
    file.execute_batch(
        "CREATE TRIGGER cut AFTER INSERT ON extent BEGIN SELECT RAISE(ABORT, 'cut'); END;",
    )
    .expect("trigger");

    assert!(
        library
            .replace_route(&plan.id, 1, &route("Plan", &[(5.0, 5.0)]))
            .is_err()
    );
    assert!(library.log_point(&point(2.1, 2.0, 30), false).is_err());

    assert_eq!(
        within(&library, near(1.0, 1.0)).1,
        std::slice::from_ref(&plan.id)
    );
    assert_eq!(within(&library, near(2.0, 2.0)).2.len(), 1);
    assert_eq!(within(&library, near(5.0, 5.0)), nothing());
    assert_eq!(within(&library, near(2.1, 2.0)), nothing());
    assert_eq!(library.tracks().expect("tracks")[0].points, 1);
}

// Criterion 7.
#[test]
fn an_area_or_a_tolerance_that_is_no_such_thing_is_refused() {
    let mut library = open("bad");
    let sail = library
        .add_track(&track(vec![zigzag(0.0, 0.0, 3)]))
        .expect("track");
    let bad = area(2.0, 1.0, 0.0, 1.0);
    let refused = Err(LibraryError::Invalid(Invalid("area")));
    assert_eq!(library.within(&bad).map(|_| ()), refused);
    assert_eq!(
        library.track_lines(&sail.id, &bad, 0.0).map(|_| ()),
        refused
    );
    for tolerance in [-1.0, f64::NAN] {
        assert_eq!(
            library.track_lines(&sail.id, &WHOLE, tolerance),
            Err(LibraryError::Invalid(Invalid("tolerance")))
        );
    }
}

// Criteria 8 and 12.
#[test]
fn a_track_is_read_where_it_is_asked_for() {
    let mut library = open("part");
    let points = zigzag(0.0, 0.0, 200);
    let sail = library
        .add_track(&track(vec![points.clone()]))
        .expect("track");

    assert_eq!(lines(&library, &sail.id, WHOLE, 0.0), vec![points.clone()]);
    // The first chunk alone, with its shared end.
    assert_eq!(
        lines(&library, &sail.id, near(0.0, 0.0), 0.0),
        vec![points[..64].to_vec()]
    );
    // Chunks that follow each other are one line.
    assert_eq!(
        lines(&library, &sail.id, area(0.6, 0.7, -1.0, 1.0), 0.0),
        vec![points[..127].to_vec()]
    );
    assert_eq!(
        within(&library, near(1.5, 0.0005)).2,
        std::slice::from_ref(&sail.id)
    );
    assert_eq!(
        lines(&library, &sail.id, near(1.5, 0.0005), 0.0),
        vec![points[126..190].to_vec()]
    );
    assert!(lines(&library, &sail.id, near(30.0, 30.0), 0.0).is_empty());
}

#[test]
fn chunks_that_do_not_follow_each_other_are_lines_of_their_own() {
    let mut library = open("apart");
    // North, then back south a degree further east.
    let mut points = zigzag(0.0, 0.0, 190);
    points.extend((0..190).map(|i| point(1.89 - f64::from(i) * 0.01, 1.0, 190 + i64::from(i))));
    let sail = library
        .add_track(&track(vec![points.clone()]))
        .expect("track");
    let found = lines(&library, &sail.id, area(0.05, 0.06, -1.0, 2.0), 0.0);
    assert_eq!(
        found,
        vec![points[..64].to_vec(), points[315..379].to_vec()]
    );
}

#[test]
fn positions_and_times_are_as_added_at_tolerance_0() {
    let mut library = open("still");
    let points = vec![
        point(1.0, 1.0, 0),
        point(1.0, 1.0, 10),
        LoggedPoint {
            time: None,
            ..point(1.0, 1.0, 0)
        },
        point(1.0, 1.0, 30),
    ];
    let sail = library
        .add_track(&track(vec![points.clone()]))
        .expect("track");
    assert_eq!(lines(&library, &sail.id, WHOLE, 0.0), vec![points.clone()]);
    assert_eq!(
        lines(&library, &sail.id, WHOLE, f64::INFINITY),
        vec![vec![points[0], points[3]]]
    );
}

// Criterion 9.
#[test]
fn no_line_crosses_a_gap() {
    let mut library = open("gap");
    let segments = vec![
        zigzag(0.0, 0.0, 64),
        zigzag(0.64, 0.0, 1),
        zigzag(0.65, 0.0, 70),
    ];
    let sail = library.add_track(&track(segments.clone())).expect("track");
    assert_eq!(lines(&library, &sail.id, WHOLE, 0.0), segments);
    // Each segment keeps its ends however coarse.
    let coarse = lines(&library, &sail.id, WHOLE, f64::INFINITY);
    assert_eq!(coarse.len(), 3);
    assert_eq!(coarse[0], vec![segments[0][0], segments[0][63]]);
    assert_eq!(coarse[1], vec![segments[1][0]]);
    assert_eq!(
        coarse[2],
        vec![segments[2][0], segments[2][63], segments[2][69]]
    );
    // The gap itself holds nothing.
    assert_eq!(within(&library, area(0.6449, 0.6451, -1.0, 1.0)), nothing());
}

// Criteria 8 and 13.
#[test]
fn the_current_track_is_found_as_it_grows() {
    let data = directory("current");
    let mut library = Library::open(&data).expect("open");
    let points = zigzag(0.0, 0.0, 100);
    for (i, logged) in points.iter().enumerate() {
        library.log_point(logged, false).expect("log");
        let here = near(
            logged.position.latitude_degrees(),
            logged.position.longitude_degrees(),
        );
        let id = within(&library, here).2.pop().expect("found at once");
        let coarse: Vec<LoggedPoint> = lines(&library, &id, WHOLE, 1000.0).concat();
        if i < 63 {
            // The unfinished chunk, whole.
            assert_eq!(coarse, points[..=i]);
        } else {
            // The finished chunk, simplified, and the rest whole.
            let mut want = vec![points[0]];
            want.extend_from_slice(&points[63..=i]);
            assert_eq!(coarse, want, "after point {i}");
        }
        // The new leg is found by area: halfway along it.
        if i > 0 {
            let before = points[i - 1].position;
            let latitude = f64::midpoint(
                before.latitude_degrees(),
                logged.position.latitude_degrees(),
            );
            assert_eq!(within(&library, near(latitude, 0.0005)).2, [id]);
        }
    }
    let id = library.tracks().expect("tracks")[0].id.clone();
    drop(library);
    let mut library = Library::open(&data).expect("open");
    assert_eq!(lines(&library, &id, WHOLE, 0.0), vec![points.clone()]);

    // A new segment finishes the chunk before it.
    let next = zigzag(5.0, 0.0, 10);
    library.log_point(&next[0], true).expect("log");
    let coarse = lines(&library, &id, WHOLE, f64::INFINITY);
    assert_eq!(
        coarse,
        vec![vec![points[0], points[63], points[99]], vec![next[0]]]
    );
    for logged in &next[1..] {
        library.log_point(logged, false).expect("log");
    }
    // So does finishing the track.
    library.finish_track().expect("finish");
    let coarse = lines(&library, &id, WHOLE, f64::INFINITY);
    assert_eq!(coarse[1], vec![next[0], next[9]]);
    assert_eq!(within(&library, near(2.5, 0.0)), nothing());
}

/// A walk of small steps from 40° N.
fn walk(steps: &[(f64, f64)]) -> Vec<LoggedPoint> {
    let (mut north, mut east) = (40.0, -70.0);
    steps
        .iter()
        .zip(0..)
        .map(|(&(up, right), seconds)| {
            north += up;
            east += right;
            point(north, east, seconds)
        })
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(40))]

    // Criteria 10 and 11.
    #[test]
    fn what_is_left_out_is_within_the_tolerance(
        steps in prop::collection::vec((-0.003..0.003f64, -0.003..0.003f64), 2..200),
        tolerance in 1.0..500.0f64,
    ) {
        let mut library = open("within");
        let points = walk(&steps);
        let sail = library.add_track(&track(vec![points.clone()])).expect("track");
        let fine = lines(&library, &sail.id, WHOLE, tolerance).concat();
        let coarse = lines(&library, &sail.id, WHOLE, tolerance * 3.0).concat();
        prop_assert!(coarse.iter().all(|p| fine.contains(p)));

        let mut kept = 0;
        for p in &points {
            if fine.get(kept + 1) == Some(p) {
                kept += 1;
                continue;
            }
            if fine[kept] == *p {
                continue;
            }
            let next = fine.get(kept + 1).expect("the last point is kept");
            let leg = Leg::new(LegKind::RhumbLine, fine[kept].position, next.position);
            let off = leg.distance_to(p.position).distance.metres();
            prop_assert!(off <= tolerance * 1.01, "{off} m from the line at {tolerance} m");
        }
        prop_assert_eq!(kept, fine.len() - 1);
    }
}
