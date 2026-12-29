//! SPEC-0199, criterion 17: the search keeps off each thing by the margin that the check gives it,
//! so that what it finds first passes the check.

use super::*;

/// The findings that block the first way that one search of the water finds.
fn blocked_at_first(chart: &Chart) -> Vec<Finding> {
    let problem = by_day();
    let area = area(problem.start, problem.goal, 1.0).unwrap();
    let mut water = Water::read(&area, chart, &Kept::default())
        .unwrap()
        .unwrap();
    water.ends = [problem.start, problem.goal]
        .map(Point::new)
        .to_vec();
    let way = search::way(&problem, &water, 0).unwrap().unwrap();
    let found = checked(&problem, &way.places, &way.levels, chart).unwrap();
    found
        .check
        .findings
        .into_iter()
        .filter(|finding| finding.kind.blocks())
        .collect()
}

fn zone(cell: &'static str, zone: u8, shape: Shape) -> Thing {
    thing(cell, Class::DataQuality, shape).values(|v| v.zone_of_confidence = Value::Given(zone))
}

/// A rock of a less detailed, unassessed chart, under a harbour chart of zone A1.
#[test]
fn a_rock_of_a_poorer_chart_keeps_that_charts_margin() {
    let mut chart = with([thing("A", Class::UnderwaterRock, point(1000.0, 200.0))]);
    chart.0.extend(sea("A", 20.0, 6));
    assert_eq!(blocked_at_first(&chart), []);
}

/// A rock in a part of its chart that is poorly surveyed, beside the straight line.
#[test]
fn a_rock_in_a_poorly_surveyed_part_keeps_that_parts_margin() {
    let chart = with([
        zone("B", 4, square(500.0, 100.0, 1500.0, 900.0)),
        thing("B", Class::UnderwaterRock, point(1000.0, 200.0)),
    ]);
    assert_eq!(blocked_at_first(&chart), []);
}

/// A shoal in a part of its chart that is poorly surveyed.
#[test]
fn a_shoal_in_a_poorly_surveyed_part_keeps_that_parts_margin() {
    let chart = with([
        zone("B", 4, square(500.0, 100.0, 1500.0, 900.0)),
        thing("B", Class::DepthArea, square(700.0, 150.0, 1300.0, 700.0)).depth(2.0),
    ]);
    assert_eq!(blocked_at_first(&chart), []);
}

/// A rock whose position the chart states to be poorly known.
#[test]
fn a_rock_keeps_the_margin_of_the_accuracy_that_it_states() {
    let rock = thing("B", Class::UnderwaterRock, point(1000.0, 200.0))
        .values(|v| v.position_accuracy = Value::Given(300.0));
    assert_eq!(blocked_at_first(&with([rock])), []);
}
