//! SPEC-0233, criteria 1 to 8: a passage of 12 km, cut into pieces of 3 km.

use super::*;
use crate::long::{Sizes, in_pieces};

const SIZES: Sizes = Sizes {
    piece: 3_000.0,
    square: 100.0,
};

fn passage(timing: RouteTiming) -> Problem {
    Problem {
        goal: at(12_000.0, 0.0),
        ..problem(timing)
    }
}

fn departing() -> Problem {
    passage(RouteTiming::Departing {
        at: NOON,
        speed: 3.0,
    })
}

fn answer(problem: &Problem, chart: &Chart) -> Solved {
    in_pieces(problem, SIZES, chart, &|| None).unwrap()
}

/// The places and length; the route must be clear.
fn sailed(problem: &Problem, chart: &Chart) -> (Vec<Position>, f64) {
    match answer(problem, chart) {
        Solved::Route {
            points,
            length,
            legs,
            check,
            ..
        } => {
            assert!(check.clear, "{check:?}");
            assert_eq!(legs.len() + 1, points.len());
            let places: Vec<_> = points.iter().map(|p| p.position).collect();
            assert!(super::super::length(places[0], problem.start) < 1.0);
            assert!(super::super::length(*places.last().unwrap(), problem.goal) < 1.0);
            (places, length.metres())
        }
        Solved::NoRoute(why) => panic!("no route: {why:?}"),
    }
}

/// A chart whose water is west and east of a strip from `west` to `east`, but for what `joins`
/// it; `land` says whether the strip is charted as land.
fn parted(west: f64, east: f64, joins: &[(f64, f64)], land: &[(f64, f64)]) -> Chart {
    let all = || square(-25_000.0, -25_000.0, 27_000.0, 25_000.0);
    let water = |w, s, e, n| thing("B", Class::DepthArea, square(w, s, e, n)).depth(20.0);
    let mut things = vec![
        thing("B", Class::Coverage, all()).values(|v| v.coverage_category = Value::Given(1)),
        thing("B", Class::DataQuality, all()).values(|v| v.zone_of_confidence = Value::Given(1)),
        water(-25_000.0, -25_000.0, west, 25_000.0),
        water(east, -25_000.0, 27_000.0, 25_000.0),
    ];
    things.extend(
        joins
            .iter()
            .map(|&(south, north)| water(west, south, east, north)),
    );
    things.extend(
        land.iter()
            .map(|&(south, north)| thing("B", Class::Land, square(west, south, east, north))),
    );
    Chart(things)
}

#[test]
fn open_water_is_sailed_in_pieces_and_nearly_straight() {
    let (places, length) = sailed(&departing(), &with([]));
    assert!((length - 12_000.0).abs() < 60.0, "{length}");
    assert!(places.len() > 3, "{places:?}");
}

#[test]
fn a_gap_narrower_than_a_square_is_found() {
    let chart = parted(
        5_990.0,
        6_010.0,
        &[(470.0, 530.0 + 150.0)],
        &[(-25_000.0, 470.0), (680.0, 25_000.0)],
    );
    let problem = departing();
    let (places, length) = sailed(&problem, &chart);
    assert!(length < 12_500.0, "{length} {places:?}");
}

#[test]
fn what_the_grid_takes_for_a_way_and_is_none_is_closed() {
    // A strip narrower than a square, with its one opening 6 km to the north.
    let chart = parted(
        5_990.0,
        6_010.0,
        &[(6_000.0, 6_400.0)],
        &[(-25_000.0, 6_000.0), (6_400.0, 25_000.0)],
    );
    let (places, _) = sailed(&departing(), &chart);
    let plane = Plane::at(origin());
    let north = places
        .iter()
        .map(|&p| plane.xy(Point::new(p)).y)
        .fold(f64::MIN, f64::max);
    assert!(north > 5_900.0, "{places:?}");
}

#[test]
fn no_way_on_the_grid_is_no_route() {
    let chart = parted(5_800.0, 6_200.0, &[], &[(-25_000.0, 25_000.0)]);
    assert_eq!(
        answer(&departing(), &chart),
        Solved::NoRoute(NoRoute::NoWay(Vec::new()))
    );
}

#[test]
fn a_passage_that_runs_out_of_time_has_no_part_of_a_route() {
    let found = in_pieces(&departing(), SIZES, &with([]), &|| Some(Halt::OutOfTime)).unwrap();
    assert_eq!(found, Solved::NoRoute(NoRoute::OutOfTime));
    let stopped = in_pieces(&departing(), SIZES, &with([]), &|| Some(Halt::Stopped));
    assert_eq!(stopped, Err(ChartQueryError::Stopped));
}

#[test]
fn an_arrival_is_timed_back_from_the_goal() {
    let problem = passage(RouteTiming::Arriving {
        at: MIDNIGHT,
        speed: 3.0,
    });
    let Solved::Route { legs, .. } = answer(&problem, &with([island()])) else {
        panic!("no route");
    };
    assert_eq!(legs.last().unwrap().arrives, Some(MIDNIGHT));
    assert!(
        legs.windows(2)
            .all(|pair| pair[0].arrives == pair[1].departs)
    );
}

/// Criterion 10: a passage wider than the 3° of one index, in open water. So far north that 4° of
/// longitude are 77 km, which keeps the test quick.
#[test]
fn a_passage_wider_than_one_index_is_solved_in_pieces() {
    let start = Position::from_degrees(80.0, 10.0).unwrap();
    let plane = Plane::at(start);
    let corner = |x, y| plane.point(Xy { x, y });
    let all = || {
        let (west, east, south, north) = (-10_000.0, 90_000.0, -20_000.0, 20_000.0);
        Shape::Area(vec![vec![
            corner(west, south),
            corner(east, south),
            corner(east, north),
            corner(west, north),
        ]])
    };
    let chart = Chart(vec![
        thing("B", Class::Coverage, all()).values(|v| v.coverage_category = Value::Given(1)),
        thing("B", Class::DataQuality, all()).values(|v| v.zone_of_confidence = Value::Given(1)),
        thing("B", Class::DepthArea, all()).depth(20.0),
    ]);
    let problem = Problem {
        start,
        goal: Position::from_degrees(80.0, 14.0).unwrap(),
        ..departing()
    };
    let solved = crate::long::solve_long(&problem, &chart, &Kept::holding(0), &|| None).unwrap();
    let Solved::Route { length, check, .. } = solved else {
        panic!("{solved:?}");
    };
    assert!(check.clear, "{check:?}");
    let direct = super::super::length(problem.start, problem.goal);
    assert!(length.metres() < direct * 1.01, "{length:?} {direct}");
}

/// Criterion 10: wider than 10° is still too far.
#[test]
fn a_passage_wider_than_ten_degrees_is_too_far() {
    let problem = Problem {
        goal: Position::from_degrees(50.0, 21.0).unwrap(),
        ..departing()
    };
    let solved = crate::long::solve_long(&problem, &with([]), &Kept::holding(0), &|| None).unwrap();
    assert!(
        matches!(solved, Solved::NoRoute(NoRoute::TooFar)),
        "{solved:?}"
    );
}

/// Criterion 10: a timing that is not allowed is said before a wide area is read, and a course with
/// nothing on it is a passage like any other.
#[test]
fn a_wide_passage_is_checked_first_and_an_empty_course_goes_in_pieces() {
    let wide = |timing| Problem {
        start: Position::from_degrees(80.0, 10.0).unwrap(),
        goal: Position::from_degrees(80.0, 14.0).unwrap(),
        ..problem(timing)
    };
    let still = wide(RouteTiming::Departing {
        at: NOON,
        speed: 0.0,
    });
    let found = crate::long::solve_long(&still, &with([]), &Kept::holding(0), &|| None);
    assert_eq!(found.unwrap_err(), ChartQueryError::BadRequest);
    let course = engine_api::RaceCourse::default();
    let solved = crate::race::solve_course(
        &wide(RouteTiming::Any),
        &course,
        100.0,
        &with([]),
        &Kept::holding(0),
        &|| None,
    )
    .unwrap();
    // The chart is far from there: the pieces find no way, where the width alone was the answer.
    assert!(
        !matches!(solved, Solved::NoRoute(NoRoute::TooFar)),
        "{solved:?}"
    );
}

/// Criterion 10: an area that would need more squares than a grid holds is drawn in larger ones.
#[test]
fn a_wide_area_has_a_coarse_grid() {
    let whole = engine_api::Area {
        south: 40.0,
        west: -130.0,
        north: 50.0,
        east: -120.0,
    };
    let found = crate::long::coarse(&departing(), &whole, 200.0, &with([]), &|| None).unwrap();
    assert!(found.is_ok(), "{found:?}");
}

/// Criterion 11: a long wall beside the start, open only at its far end, 13 km north, and an end
/// just across it. The two ends alone have the router look 11 km north; the way between them,
/// which a piece of a passage has from the coarse pass, is held by the area that is looked at.
#[test]
fn a_piece_that_goes_far_round_is_looked_for_along_its_way() {
    let water = |w, s, e, n| thing("B", Class::DepthArea, square(w, s, e, n)).depth(20.0);
    let all = || square(-25_000.0, -25_000.0, 27_000.0, 25_000.0);
    let chart = Chart(vec![
        thing("B", Class::Coverage, all()).values(|v| v.coverage_category = Value::Given(1)),
        thing("B", Class::DataQuality, all()).values(|v| v.zone_of_confidence = Value::Given(1)),
        water(-25_000.0, -25_000.0, 1_400.0, 25_000.0),
        water(1_600.0, -25_000.0, 27_000.0, 25_000.0),
        water(1_400.0, 13_000.0, 1_600.0, 25_000.0),
        thing(
            "B",
            Class::Land,
            square(1_400.0, -25_000.0, 1_600.0, 13_000.0),
        ),
    ]);
    let problem = Problem {
        goal: at(3_000.0, -5_000.0),
        ..departing()
    };
    let kept = Kept::holding(0);
    let straight = super::super::solve(&problem, &chart, &kept, &|| None).unwrap();
    assert!(
        matches!(straight, Solved::NoRoute(NoRoute::NoWay(_))),
        "{straight:?}"
    );
    let way = [at(0.0, 13_500.0), at(3_000.0, 13_500.0)];
    let solved = super::super::solve_through(&problem, &way, &chart, &kept, &|| None).unwrap();
    let Solved::Route { check, length, .. } = solved else {
        panic!("{solved:?}");
    };
    assert!(check.clear, "{check:?}");
    assert!(length.metres() > 30_000.0, "{length:?}");
}

fn boxed(south: f64, west: f64, north: f64, east: f64) -> Area {
    Area {
        south,
        west,
        north,
        east,
    }
}

/// Criterion 11: what `area` is widened to for a way through `places`, at `times` the margin.
#[track_caller]
fn held(area: Area, places: &[(f64, f64)], times: f64, wanted: Area) {
    let places: Vec<_> = places
        .iter()
        .map(|&(latitude, longitude)| Position::from_degrees(latitude, longitude).unwrap())
        .collect();
    let found = super::super::holding(area, &places, times);
    for (found, wanted) in [
        (found.south, wanted.south),
        (found.west, wanted.west),
        (found.north, wanted.north),
        (found.east, wanted.east),
    ] {
        assert!((found - wanted).abs() < 1e-9, "{found} and not {wanted}");
    }
}

/// Criterion 11: 3 NM is 0.05° of latitude, and at 60° north 0.1° of longitude.
#[test]
fn an_area_is_widened_to_hold_the_way_with_the_margin_about_it() {
    let area = boxed(59.9, 10.0, 60.1, 10.4);
    held(area, &[(60.0, 10.2)], 1.0, area);
    let across = |latitude: f64| 0.05 / latitude.to_radians().cos();
    let north = boxed(59.9, 10.0, 60.35, 10.4);
    held(area, &[(60.3, 10.2)], 1.0, north);
    held(
        area,
        &[(60.3, 10.21)],
        2.0,
        boxed(59.9, 10.0, 60.4, 10.21 + 2.0 * across(60.3)),
    );
    held(area, &[(59.7, 10.2)], 1.0, boxed(59.65, 10.0, 60.1, 10.4));
    let east = boxed(59.9, 10.0, 60.1, 10.6 + across(60.0));
    held(area, &[(60.0, 10.6)], 1.0, east);
    let west = boxed(59.9, 9.8 - across(60.0), 60.1, 10.4);
    held(area, &[(60.0, 9.8)], 1.0, west);
    held(
        area,
        &[(60.0, 9.8), (60.0, 10.6)],
        1.0,
        boxed(59.9, 9.7, 60.1, 10.7),
    );
}

#[test]
fn an_area_is_widened_across_the_date_line_and_near_a_pole() {
    let area = boxed(59.9, 179.8, 60.1, -179.8);
    held(
        area,
        &[(60.0, -179.5)],
        1.0,
        boxed(59.9, 179.8, 60.1, -179.4),
    );
    held(
        area,
        &[(60.0, 179.5)],
        1.0,
        boxed(59.9, 179.4, 60.1, -179.8),
    );
    // Near a pole a degree of longitude is taken as no less than a tenth of one of latitude, and
    // the area stops short of the pole.
    held(
        boxed(89.0, 10.0, 89.5, 12.0),
        &[(89.88, 11.0)],
        1.0,
        boxed(89.0, 10.0, 89.9, 12.0),
    );
    held(
        boxed(-89.5, 10.0, -89.0, 12.0),
        &[(-89.88, 10.2)],
        1.0,
        boxed(-89.9, 9.7, -89.0, 12.0),
    );
}

/// Criterion 11: an area is never made wider than the 3° of one index.
#[test]
fn an_area_that_the_way_would_make_too_wide_is_left_as_it_was() {
    let area = boxed(0.0, 0.0, 1.0, 1.0);
    held(area, &[(3.5, 0.5)], 1.0, area);
    held(area, &[(0.5, 3.5)], 1.0, area);
    held(area, &[(2.95, 0.5)], 1.0, boxed(-0.0, 0.0, 3.0, 1.0));
    held(area, &[(0.0, 2.95)], 1.0, boxed(-0.05, 0.0, 1.0, 3.0));
}
