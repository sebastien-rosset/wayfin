use engine_api::{Invalid, Leg, LegMethod, Route, RoutePoint, Waypoint};
use geodesy::Position;

use super::*;

fn at(latitude: f64, longitude: f64) -> Position {
    Position::from_degrees(latitude, longitude).expect("position")
}

fn point(latitude: f64, longitude: f64) -> RoutePoint {
    RoutePoint {
        extras: Default::default(),
        position: at(latitude, longitude),
        name: String::new(),
        waypoint: None,
        leg: Leg::default(),
        margins: None,
    }
}

fn waypoint() -> Waypoint {
    Waypoint {
        extras: Default::default(),
        name: "Anchorage".to_owned(),
        position: at(37.8, -122.4),
        note: String::new(),
    }
}

fn route() -> Route {
    Route {
        profile: None,
        extras: Default::default(),
        name: "Home".to_owned(),
        note: String::new(),
        points: vec![point(0.0, 0.0), point(0.0, 1.0)],
    }
}

#[test]
fn the_limits_of_a_waypoint_name_the_field() {
    assert_eq!(check_waypoint(&waypoint()), Ok(()));
    let with = |change: fn(&mut Waypoint)| {
        let mut w = waypoint();
        change(&mut w);
        check_waypoint(&w)
    };
    assert_eq!(with(|w| w.name = "é".repeat(MAX_NAME)), Ok(()));
    assert_eq!(
        with(|w| w.name = "é".repeat(MAX_NAME + 1)),
        Err(Invalid("name"))
    );
    assert_eq!(with(|w| w.name = String::new()), Err(Invalid("name")));
    assert_eq!(with(|w| w.name = "  ".to_owned()), Err(Invalid("name")));
    assert_eq!(with(|w| w.name = "a\u{1}".to_owned()), Err(Invalid("name")));
    assert_eq!(with(|w| w.note = "a\n\tb\r".to_owned()), Ok(()));
    assert_eq!(
        with(|w| w.note = "a".repeat(MAX_NOTE + 1)),
        Err(Invalid("note"))
    );
    assert_eq!(
        with(|w| w.note = "\u{fffe}".to_owned()),
        Err(Invalid("note"))
    );
}

#[test]
fn the_limits_of_a_route_name_the_field() {
    assert_eq!(check_route(&route()), Ok(()));
    let with = |change: fn(&mut Route)| {
        let mut r = route();
        change(&mut r);
        check_route(&r)
    };
    assert_eq!(with(|r| r.name = String::new()), Err(Invalid("name")));
    assert_eq!(with(|r| r.points.clear()), Err(Invalid("points")));
    assert_eq!(
        with(|r| r.points = vec![point(0.0, 0.0); MAX_POINTS]),
        Ok(())
    );
    assert_eq!(
        with(|r| r.points = vec![point(0.0, 0.0); MAX_POINTS + 1]),
        Err(Invalid("points"))
    );
    assert_eq!(
        with(|r| r.points[1].name = "a".repeat(MAX_NAME + 1)),
        Err(Invalid("point name"))
    );
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let mut r = route();
        r.points[1].leg.arrival_radius = Some(bad);
        assert_eq!(check_route(&r), Err(Invalid("arrival radius")), "{bad}");
        let mut r = route();
        r.points[1].leg.cross_track_limit = Some(bad);
        assert_eq!(check_route(&r), Err(Invalid("cross-track limit")), "{bad}");
    }
    assert_eq!(
        with(|r| r.points[0].leg.method = LegMethod::GreatCircle),
        Err(Invalid("first point's leg"))
    );
}

#[test]
fn the_length_follows_the_method_of_each_leg() {
    let mut r = Route {
        points: vec![point(60.0, 0.0), point(60.0, 90.0)],
        ..route()
    };
    let rhumb = length(&r);
    r.points[1].leg.method = LegMethod::GreatCircle;
    let great = length(&r);
    // Along the parallel of 60 degrees it is half the length along the equator.
    assert!((rhumb - 5_021_000.0).abs() < 10_000.0, "{rhumb}");
    assert!(great < rhumb - 100_000.0, "{great}");
    r.points.truncate(1);
    assert!(length(&r).abs() < 1e-9);
}

mod simplified;

#[test]
fn a_route_has_neither_an_elevation_nor_a_time() {
    // SPEC-0103, criterion 16.
    let mut high = route();
    high.extras.elevation = Some(1.0);
    let mut timed = route();
    timed.extras.time = Some(0);
    for refused in [high, timed] {
        assert_eq!(
            check_route(&refused),
            Err(Invalid("elevation or time of a route"))
        );
    }
}
