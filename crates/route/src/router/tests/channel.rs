//! SPEC-0204: dredged channels. The channel runs east from 200 m west of the start to 200 m east
//! of the goal, 200 m wide, north of the line between the places at its ends.

use super::*;

/// The water of a harbour chart of `around` metres, with a dredged area that charts no depth and
/// the depth taken for it from `south` to `north` metres.
fn channel(around: f64, taken: f64, south: f64, north: f64) -> Chart {
    let all = || square(-25_000.0, -25_000.0, 27_000.0, 25_000.0);
    let dredged = square(-200.0, south, 2200.0, north);
    let (Shape::Area(mut rings), Shape::Area(hole)) = (all(), dredged.clone()) else {
        unreachable!()
    };
    // As a chart draws it: the depth area has a hole where the dredged area lies.
    rings.extend(hole);
    Chart(vec![
        thing("B", Class::Coverage, all()).values(|v| v.coverage_category = Value::Given(1)),
        thing("B", Class::DepthArea, Shape::Area(rings)).depth(around),
        thing("B", Class::DredgedArea, dredged).values(|v| {
            v.depth_from = Value::Unknown;
            v.depth_taken = Value::Given(taken);
        }),
        thing("B", Class::DataQuality, all()).values(|v| v.zone_of_confidence = Value::Given(1)),
    ])
}

/// SPEC-0204, criterion 2.
#[test]
fn a_route_stays_in_a_channel_whose_depth_is_taken_and_says_so() {
    let chart = channel(20.0, 20.0, 150.0, 350.0);
    let problem = Problem {
        start: at(0.0, 250.0),
        goal: at(2000.0, 250.0),
        ..by_day()
    };
    let Solved::Route { points, check, .. } = solve(&problem, &chart, &Kept::default()).unwrap()
    else {
        panic!("no route")
    };
    assert_eq!(points.len(), 2, "{points:?}");
    let noted = check
        .findings
        .iter()
        .any(|f| f.kind == FindingKind::DredgedDepthTaken { depth: 20.0 });
    assert!(noted, "{:?}", check.findings);
}

/// The route in water of 20 m past a channel of charted depth between `south` and `north`.
fn past(preference: f64, taken: f64, south: f64, north: f64) -> (Vec<Position>, f64) {
    let problem = Problem {
        channel_preference: preference,
        ..by_day()
    };
    route(&problem, &channel(20.0, taken, south, north))
}

/// Whether the route goes as far north as the channel.
fn goes_north_to(points: &[Position], south: f64) -> bool {
    points
        .iter()
        .any(|&point| point.latitude_degrees() >= at(0.0, south).latitude_degrees())
}

/// SPEC-0204, criteria 4 and 7.
#[test]
fn a_channel_that_is_a_little_longer_is_taken() {
    let (points, length) = past(0.25, 20.0, 150.0, 350.0);
    assert!(goes_north_to(&points, 150.0), "{points:?}");
    let sailed: f64 = points
        .windows(2)
        .map(|pair| super::super::length(pair[0], pair[1]))
        .sum();
    assert!((length - sailed).abs() < 0.001, "{length} {sailed}");
    assert!(length < 2500.0, "{length}");
}

/// SPEC-0204, criterion 5.
#[test]
fn a_channel_too_far_off_or_with_no_preference_is_left() {
    for (preference, south) in [(0.25, 600.0), (0.0, 150.0)] {
        let (points, _) = past(preference, 20.0, south, south + 200.0);
        assert_eq!(points.len(), 2, "{preference} {south}: {points:?}");
    }
}

/// SPEC-0204, criterion 6.
#[test]
fn a_channel_too_shallow_is_kept_out_of() {
    // Where criterion 4 takes a channel, one of 1 m is not looked at.
    let (points, _) = past(1.0, 1.0, 150.0, 350.0);
    assert_eq!(points.len(), 2, "{points:?}");
}
