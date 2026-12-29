//! SPEC-0203, criteria 2 to 4: margins lowered only where no way keeps them.

use super::*;

/// The route's places and what it warns of; it must be clear of what it was searched under.
fn warned(problem: &Problem, chart: &Chart) -> (Vec<Position>, Vec<Finding>) {
    match solve(problem, chart, &Kept::default()).unwrap() {
        Solved::Route {
            points,
            check,
            warnings,
            ..
        } => {
            assert!(check.clear, "{check:?}");
            (points.iter().map(|p| p.position).collect(), warnings)
        }
        Solved::NoRoute(why) => panic!("no route: {why:?}"),
    }
}

/// How far from the middle of the gap the line crosses the walls.
fn off_middle(places: &[Position]) -> f64 {
    (-50..=50)
        .map(f64::from)
        .min_by(|a, b| passes(places, 1000.0, *a).total_cmp(&passes(places, 1000.0, *b)))
        .unwrap()
        .abs()
}

// SPEC-0203, criterion 2.
#[test]
fn a_way_that_keeps_what_is_wanted_is_taken_without_a_warning() {
    let wall = |from: f64, to: f64| thing("B", Class::Land, square(900.0, from, 1100.0, to));
    // A gap of 60 m on the line, and one of 300 m far off it.
    let chart = with([
        wall(-24_000.0, -30.0),
        wall(30.0, 1_500.0),
        wall(1_800.0, 24_000.0),
    ]);
    let mut problem = by_day();
    problem.minimum.land = 5.0;
    let (places, warnings) = warned(&problem, &chart);
    assert_eq!(warnings, []);
    assert!(passes(&places, 1000.0, 1650.0) < 100.0, "{places:?}");
}

// SPEC-0203, criterion 3: nearer only where the way needs it, near the middle there.
#[test]
fn a_gap_narrower_than_wanted_is_taken_with_a_warning() {
    let (mut problem, mut chart) = walls(100.0);
    problem.minimum.land = 20.0;
    chart.0.push(thing(
        "B",
        Class::Land,
        square(1500.0, -100.0, 1600.0, 100.0),
    ));
    let (places, warnings) = warned(&problem, &chart);
    assert!(off_middle(&places) <= 8.0, "{places:?}");
    assert!(!warnings.is_empty());
    for found in &warnings {
        assert_eq!(found.class, Some(Class::Land), "{found:?}");
        let distance = found.distance.metres();
        assert!((40.0..52.0).contains(&distance), "{found:?}");
    }
    // The island beyond the walls is still given what is wanted.
    for x in [1500.0, 1600.0] {
        let near = passes(&places, x, 100.0).min(passes(&places, x, -100.0));
        assert!(near >= 52.0, "{near}");
    }
}

// SPEC-0203, criterion 4: below the minimum, the way whose worst place is farthest from things.
#[test]
fn a_gap_narrower_than_the_minimum_is_the_least_bad_way() {
    let (mut problem, chart) = walls(30.0);
    problem.minimum.land = 20.0;
    let (places, warnings) = warned(&problem, &chart);
    assert!(off_middle(&places) <= 5.0, "{places:?}");
    let distance = warnings
        .iter()
        .map(|found| found.distance.metres())
        .fold(f64::INFINITY, f64::min);
    // From the line: half the beam, a quarter of the minimum and the chart's own 5 m of position
    // margin at least, and no more than half the gap.
    assert!((11.9..15.0).contains(&distance), "{warnings:?}");
}

// SPEC-0203, criterion 4: the depth wanted under the keel is given up, the draft never. The
// boat draws 2 m, wants 0.5 m under it, and zone A1 asks another 0.52 m.
#[test]
fn the_depth_under_the_keel_is_given_up_in_steps() {
    let across = |depth: f64| {
        let shoal = square(900.0, -24_000.0, 1100.0, 24_000.0);
        with([thing("B", Class::DepthArea, shoal).depth(depth)])
    };
    let mut problem = by_day();
    problem.minimum.under_keel = 0.3;
    for depth in [2.9, 2.6] {
        let (_, warnings) = warned(&problem, &across(depth));
        assert!(!warnings.is_empty(), "{depth}");
    }
    for depth in [2.4, 1.9] {
        assert_eq!(none(&problem, &across(depth)), NoRoute::NoWay, "{depth}");
    }
}

// SPEC-0203, criterion 3: a route of one leg, all of it nearer than wanted, warns, and only of what
// is nearer: the cable that it is let pass under blocks nothing.
#[test]
fn a_straight_way_that_is_nearer_than_wanted_is_warned_of() {
    let wall = |from: f64, to: f64| thing("B", Class::Land, square(900.0, from, 1100.0, to));
    let line = Shape::Line(vec![m(400.0, -24_000.0), m(400.0, 24_000.0)]);
    let cable = thing("B", Class::OverheadCable, line)
        .values(|v| v.vertical_clearance = Value::Given(60.0));
    let chart = with([wall(-24_000.0, -35.0), wall(35.0, 24_000.0), cable]);
    let mut problem = by_day();
    problem.minimum.land = 20.0;
    problem.day.cable_margin = Some(5.0);
    problem.night.cable_margin = Some(5.0);
    let (places, warnings) = warned(&problem, &chart);
    assert_eq!(places.len(), 2);
    assert!(!warnings.is_empty());
    for found in &warnings {
        assert_eq!(found.class, Some(Class::Land), "{found:?}");
        let distance = found.distance.metres();
        assert!((27.0..36.0).contains(&distance), "{found:?}");
    }
}

// SPEC-0203, criteria 3 and 4: each margin in steps from wanted to the minimum, then towards
// nothing; a minimum above what is wanted is what is wanted.
#[test]
fn each_margin_is_lowered_level_by_level() {
    let wanted = CheckLimits {
        under_keel: 1.0,
        land: 100.0,
        dangers: 90.0,
        lit_marks: 80.0,
        unlit_marks: 70.0,
        structures: 60.0,
        zone_margin: 500.0,
        ..DAY
    };
    let mut problem = by_day();
    problem.minimum = Margins {
        under_keel: 0.2,
        land: 20.0,
        dangers: 10.0,
        lit_marks: 40.0,
        unlit_marks: 30.0,
        structures: 120.0,
        zone_margin: 100.0,
    };
    let at = |level| {
        let l = super::super::levels::lowered(wanted, &problem.minimum, level);
        [
            l.under_keel,
            l.land,
            l.dangers,
            l.lit_marks,
            l.unlit_marks,
            l.structures,
            l.zone_margin,
        ]
    };
    let expected = [
        (0, [1.0, 100.0, 90.0, 80.0, 70.0, 60.0, 500.0]),
        (1, [0.8, 80.0, 70.0, 70.0, 60.0, 60.0, 400.0]),
        (4, [0.2, 20.0, 10.0, 40.0, 30.0, 60.0, 100.0]),
        (5, [0.1, 10.0, 5.0, 20.0, 15.0, 30.0, 50.0]),
        (6, [0.05, 5.0, 2.5, 10.0, 7.5, 15.0, 25.0]),
        (7, [0.0; 7]),
    ];
    for (level, values) in expected {
        let found = at(level);
        for (found, value) in found.iter().zip(values) {
            assert!((found - value).abs() < 1e-9, "{level}: {:?}", at(level));
        }
    }
}
