//! SPEC-0203, criterion 14: what a client saves of a planned route.

use geodesy::{Distance, Position};

use super::*;
use crate::{ActiveCourse, CoursePoint, FindingKind};

fn profile() -> RoutingProfile {
    let settings = ProfileSettings {
        under_keel: 0.5,
        overhead: 1.0,
        land: 50.0,
        dangers: 50.0,
        lit_marks: 20.0,
        unlit_marks: 30.0,
        structures: 20.0,
        zone_margin: 500.0,
        lane_angle: 0.5,
        cable_margin: None,
        channel_preference: 0.25,
        turbulence_detour: 1.0,
        course_mark: 100.0,
        traffic_rules: true,
        avoid_ship_channels: false,
        avoid_schemes: false,
        scheme_distance: 200.0,
    };
    let margins = Margins {
        under_keel: 0.3,
        land: 25.0,
        dangers: 25.0,
        lit_marks: 10.0,
        unlit_marks: 15.0,
        structures: 10.0,
        zone_margin: 50.0,
    };
    RoutingProfile {
        id: "standard".to_owned(),
        name: "Standard".to_owned(),
        settings,
        night: settings,
        night_begins: crate::NightBegins::Sunset,
        minimum: margins,
        close_quarters: CloseQuarters {
            margins,
            length: 2_000.0,
        },
        less_safe: Vec::new(),
        solve_time_limit: 600.0,
    }
}

#[test]
fn each_point_has_the_set_and_the_warnings_of_the_leg_that_ends_there() {
    let place = |longitude| Position::from_degrees(10.0, longitude).unwrap();
    let sets = [LegSet::CloseQuarters, LegSet::Passage];
    let warning = |leg, metres| Finding {
        leg,
        kind: FindingKind::Land,
        position: place(1.0),
        along: Distance::from_metres(1.0),
        distance: Distance::from_metres(metres),
        cell: None,
        place: None,
        class: None,
        from_data_quality: false,
    };
    let point = |longitude, set| CheckPoint {
        position: place(longitude),
        method: LegMethod::Rhumb,
        set,
    };
    let planned = PlannedRoute {
        points: vec![
            point(1.0, None),
            point(2.0, Some(sets[0])),
            point(3.0, Some(sets[1])),
        ],
        length: Distance::from_metres(2.0),
        cut_short: false,
        checked: CheckedRoute {
            profile: profile(),
            legs: sets
                .into_iter()
                .map(|set| CheckedLeg {
                    departs: None,
                    arrives: None,
                    night: false,
                    set: Some(set),
                })
                .collect(),
            check: RouteCheck::default(),
            warnings: vec![warning(1, 7.0), warning(0, 3.0), warning(1, 9.0)],
            water: Vec::new(),
        },
    };
    let kept: Vec<_> = planned
        .route_points()
        .into_iter()
        .map(|point| {
            point.margins.map(|margins| {
                let distances: Vec<_> = margins
                    .warnings
                    .iter()
                    .map(|found| found.distance.metres())
                    .collect();
                (margins.set, distances)
            })
        })
        .collect();
    assert_eq!(
        kept,
        [
            None,
            Some((sets[0], vec![3.0])),
            Some((sets[1], vec![7.0, 9.0])),
        ]
    );
}

// Criterion 10.
#[test]
fn only_a_leg_with_no_set_or_on_passage_may_be_steered() {
    let course = |set: Option<LegSet>| ActiveCourse {
        destination: CoursePoint {
            position: Position::from_degrees(1.0, 2.0).unwrap(),
            name: String::new(),
        },
        leg_start: Position::from_degrees(1.0, 1.0).unwrap(),
        method: LegMethod::Rhumb,
        margins: set.map(|set| LegMargins {
            set,
            warnings: Vec::new(),
        }),
        route: None,
        arrived: false,
        restored: false,
        values: None,
    };
    for (set, may) in [
        (None, true),
        (Some(LegSet::Passage), true),
        (Some(LegSet::CloseQuarters), false),
        (Some(LegSet::BelowMinimum), false),
    ] {
        assert_eq!(course(set).may_steer(), may, "{set:?}");
    }
}

// SPEC-0206, criterion 11.
#[test]
fn a_solve_is_stopped_once_it_is_told_to() {
    let stop = Stop::default();
    assert!(!stop.stopped());
    stop.stop();
    assert!(stop.stopped());
}

// SPEC-0197, criterion 9: the almanac's sunset and the ends of the three twilights.
#[test]
fn the_sun_height_at_which_each_night_begins() {
    for (begins, degrees) in [
        (NightBegins::Sunset, -0.833),
        (NightBegins::CivilTwilight, -6.0),
        (NightBegins::NauticalTwilight, -12.0),
        (NightBegins::AstronomicalTwilight, -18.0),
    ] {
        assert!((begins.sun_elevation_degrees() - degrees).abs() < 1e-12);
    }
}
