//! SPEC-0203, criterion 7: a berth that even close quarters do not keep.

use super::*;

/// Close quarters of 500 m, and minima that the sea keeps.
fn berth() -> Problem {
    let mut problem = by_day();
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
        length: 500.0,
    };
    problem
}

fn shoal(west: f64, south: f64, east: f64, north: f64, depth: f64) -> Thing {
    thing("B", Class::DepthArea, square(west, south, east, north)).depth(depth)
}

/// The depths that the warnings name, none of them farther than 500 m from the start.
fn depths(warnings: &[Finding]) -> Vec<f64> {
    assert!(!warnings.is_empty());
    let plane = Plane::at(origin());
    warnings
        .iter()
        .map(|found| {
            let at = plane.xy(Point::new(found.position));
            assert!(at.x.hypot(at.y) < 500.0, "{found:?}");
            match found.kind {
                FindingKind::Shallow { depth } => depth,
                _ => f64::NAN,
            }
        })
        .collect()
}

/// The places and warnings of a route that the check does not find clear.
fn unclear(problem: &Problem, chart: &Chart) -> (Vec<Position>, Vec<Finding>) {
    match solve(problem, chart, &Kept::default()).unwrap() {
        Solved::Route {
            points,
            check,
            warnings,
            ..
        } => {
            assert!(!check.clear);
            (points.iter().map(|p| p.position).collect(), warnings)
        }
        Solved::NoRoute(why) => panic!("no route: {why:?}"),
    }
}

// SPEC-0203, criterion 7: the boat draws 2 m and floats in a basin charted 1 m.
#[test]
fn a_shallow_berth_is_left_with_a_warning() {
    let chart = with([shoal(-100.0, -100.0, 100.0, 100.0, 1.0)]);
    let (_, warnings) = unclear(&berth(), &chart);
    assert!(depths(&warnings).iter().all(|&depth| depth == 1.0));
}

// SPEC-0203, criterion 7: the deepest charted way, though it is the longer one.
#[test]
fn the_deepest_way_out_is_taken() {
    // 0.3 m all round the start, but for 1.6 m away to the west.
    let chart = with([
        shoal(60.0, -100.0, 150.0, 100.0, 0.3),
        shoal(-150.0, 60.0, 60.0, 100.0, 0.3),
        shoal(-150.0, -100.0, 60.0, -60.0, 0.3),
        shoal(-60.0, -60.0, 60.0, 60.0, 1.6),
        shoal(-150.0, -60.0, -60.0, 60.0, 1.6),
    ]);
    let (places, warnings) = unclear(&berth(), &chart);
    for (found, depth) in warnings.iter().zip(depths(&warnings)) {
        // The 0.3 m is near, as the wanted values say, and not crossed.
        assert!(depth == 1.6 || found.distance.metres() >= 2.0, "{found:?}");
    }
    let west = Plane::at(origin()).xy(Point::new(places[1])).x;
    assert!(west < -100.0, "{places:?}");
}

// SPEC-0203, criterion 7.
#[test]
fn an_unsurveyed_berth_or_one_of_no_known_depth_is_left() {
    let unsurveyed = thing(
        "B",
        Class::UnsurveyedArea,
        square(-100.0, -100.0, 100.0, 100.0),
    );
    let unknown = thing("B", Class::DepthArea, square(-100.0, -100.0, 100.0, 100.0));
    for basin in [unsurveyed, unknown] {
        let (_, warnings) = unclear(&berth(), &with([basin]));
        assert!(!warnings.is_empty());
    }
}

// SPEC-0203, criterion 7: a rock shallower than the draft is gone round, not over.
#[test]
fn a_rock_is_never_passed_over() {
    let rock = thing("B", Class::UnderwaterRock, point(60.0, 0.0))
        .values(|v| v.sounding_depth = Value::Given(0.5));
    let chart = with([shoal(-100.0, -100.0, 100.0, 100.0, 1.0), rock]);
    let (places, _) = unclear(&berth(), &chart);
    assert!(passes(&places, 60.0, 0.0) >= 2.0, "{places:?}");
}

// SPEC-0203, criterion 7: at sea the draft is never given up.
#[test]
fn a_shoal_far_from_both_ends_still_bars_the_way() {
    let chart = with([shoal(900.0, -24_000.0, 1100.0, 24_000.0, 1.0)]);
    assert_eq!(none(&berth(), &chart), NoRoute::NoWay);
}

// SPEC-0203, criterion 7: a start nearer to land than even close quarters ask is left, with a
// warning.
#[test]
fn a_start_hard_against_land_is_left_with_a_warning() {
    let mut problem = berth();
    problem.minimum.land = 20.0;
    problem.close.margins.land = 10.0;
    let chart = with([thing("B", Class::Land, square(-20.0, 5.0, 20.0, 40.0))]);
    let (_, warnings) = warned(&problem, &chart);
    assert!(
        warnings
            .iter()
            .any(|found| found.class == Some(Class::Land))
    );
}
