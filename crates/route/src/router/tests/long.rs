//! SPEC-0232, criteria 1 to 8: a passage of 12 km, cut into pieces of 3 km.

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
