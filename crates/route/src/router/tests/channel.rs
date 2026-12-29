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
    let Solved::Route { points, check, .. } =
        solve(&problem, &chart, &Kept::default(), &|| None).unwrap()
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
