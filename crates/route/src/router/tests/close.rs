//! SPEC-0203, criteria 5 and 6: close quarters, from an end that no way leaves or reaches while
//! keeping the minimum.

use super::*;

/// A basin of 60 m by 60 m round the start, open to the east by `gap` metres.
fn basin(gap: f64) -> Chart {
    let wall = |west, south, east, north| thing("B", Class::Land, square(west, south, east, north));
    with([
        wall(-40.0, 30.0, 40.0, 40.0),
        wall(-40.0, -40.0, 40.0, -30.0),
        wall(-40.0, -30.0, -30.0, 30.0),
        wall(30.0, gap / 2.0, 40.0, 30.0),
        wall(30.0, -30.0, 40.0, -gap / 2.0),
    ])
}

fn close(mut problem: Problem) -> Problem {
    problem.minimum.land = 20.0;
    problem.close = CloseQuarters {
        margins: Margins {
            under_keel: 0.2,
            land: 0.5,
            dangers: 0.5,
            lit_marks: 0.5,
            unlit_marks: 0.5,
            structures: 0.5,
            zone_margin: 0.0,
        },
        length: 1_000.0,
    };
    problem
}

/// The warnings are all of the basin, so no leg beyond it is nearer than wanted.
fn only_in_the_basin(warnings: &[Finding], centre: f64) {
    assert!(!warnings.is_empty());
    let plane = Plane::at(origin());
    for found in warnings {
        let x = plane.xy(Point::new(found.position)).x;
        assert!((x - centre).abs() < 150.0, "{found:?}");
    }
}

// SPEC-0203, criterion 5: out of the basin.
#[test]
fn a_basin_is_left_under_close_quarters() {
    let problem = close(by_day());
    let (places, warnings) = warned(&problem, &basin(8.0));
    assert!(passes(&places, 35.0, 0.0) < 2.0, "{places:?}");
    only_in_the_basin(&warnings, 0.0);
}

// SPEC-0203, criterion 5: and into it.
#[test]
fn a_basin_is_entered_under_close_quarters() {
    let mut problem = close(by_day());
    (problem.start, problem.goal) = (problem.goal, problem.start);
    let (places, warnings) = warned(&problem, &basin(8.0));
    assert!(passes(&places, 35.0, 0.0) < 2.0, "{places:?}");
    only_in_the_basin(&warnings, 0.0);
}

// SPEC-0203, criterion 7: a basin closed by land has no route.
#[test]
fn a_closed_basin_has_no_route() {
    assert!(matches!(
        none(&close(by_day()), &basin(0.0)),
        NoRoute::NoWay(_)
    ));
}

// SPEC-0203, criterion 6: close quarters reach no farther than their length from an end.
#[test]
fn close_quarters_end_at_their_length() {
    // A gap 1 km from both ends, narrower than the minimum.
    let wall = |from: f64, to: f64| thing("B", Class::Land, square(990.0, from, 1010.0, to));
    let chart = with([wall(-24_000.0, -4.0), wall(4.0, 24_000.0)]);
    let mut problem = close(by_day());
    problem.close.length = 500.0;
    let (_, warnings) = warned(&problem, &chart);
    // It is the least bad way there, and keeps nothing of the minimum.
    let distance = warnings.iter().map(|w| w.distance.metres());
    assert!(distance.fold(f64::INFINITY, f64::min) < 2.5, "{warnings:?}");
}

// SPEC-0203, criterion 5: an end in open water has no leg under close quarters.
#[test]
fn open_water_is_not_close_quarters() {
    route(&close(by_day()), &with([island()]));
}
