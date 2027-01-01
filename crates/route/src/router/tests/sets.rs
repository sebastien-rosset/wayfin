//! SPEC-0203, criterion 9: each leg names its set, and a check judges it by that set.

use engine_api::{CheckedLeg, CheckedRoute, LegSet, PlannedRoute, RoutingProfile};

use super::*;
use crate::sets::{Judged, Margined, judge};

fn margins(problem: &Problem) -> Margined {
    Margined {
        day: problem.day,
        night: problem.night,
        night_begins: problem.night_begins,
        minimum: problem.minimum,
        close: problem.close,
    }
}

/// The sets of the router's route, which a check of the same points repeats.
fn repeated(problem: &Problem, chart: &Chart) -> Vec<LegSet> {
    let Solved::Route {
        points,
        legs,
        check,
        warnings,
        ..
    } = solve(problem, chart, &Kept::default(), &|| None).unwrap()
    else {
        panic!("no route");
    };
    let judged = judge(&points, &margins(problem), &problem.timing, chart).unwrap();
    assert_eq!(judged.legs, legs);
    assert_eq!(judged.check, check);
    assert_eq!(judged.warnings, warnings);
    let named: Vec<_> = points.iter().skip(1).map(|point| point.set).collect();
    assert_eq!(named, legs.iter().map(|leg| leg.set).collect::<Vec<_>>());
    named.into_iter().map(Option::unwrap).collect()
}

#[test]
fn a_leg_at_or_nearer_than_wanted_is_on_passage() {
    let sets = repeated(&by_day(), &with([island()]));
    assert!(sets.iter().all(|&set| set == LegSet::Passage), "{sets:?}");
    let (mut problem, chart) = walls(100.0);
    problem.minimum.land = 20.0;
    let sets = repeated(&problem, &chart);
    assert!(sets.iter().all(|&set| set == LegSet::Passage), "{sets:?}");
}

#[test]
fn a_leg_nearer_than_the_minimum_says_so() {
    let (mut problem, chart) = walls(30.0);
    problem.minimum.land = 20.0;
    let sets = repeated(&problem, &chart);
    assert!(sets.contains(&LegSet::BelowMinimum), "{sets:?}");
    assert!(sets.contains(&LegSet::Passage), "{sets:?}");
}

#[test]
fn a_way_out_of_a_berth_is_in_close_quarters() {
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
    let shoal = thing("B", Class::DepthArea, square(-100.0, -100.0, 100.0, 100.0)).depth(1.0);
    let sets = repeated(&problem, &with([shoal]));
    assert_eq!(sets.first(), Some(&LegSet::CloseQuarters), "{sets:?}");
    assert_eq!(sets.last(), Some(&LegSet::Passage), "{sets:?}");
}

/// A line drawn by hand that passes 30 m north of an island, every leg of the set.
fn past(set: Option<LegSet>, problem: &Problem) -> Judged {
    let line: Vec<_> = [at(0.0, 330.0), at(2000.0, 330.0)]
        .into_iter()
        .map(|position| CheckPoint {
            position,
            method: LegMethod::Rhumb,
            set,
        })
        .collect();
    judge(&line, &margins(problem), &problem.timing, &with([island()])).unwrap()
}

#[test]
fn a_leg_is_judged_by_its_set() {
    let mut problem = by_day();
    problem.minimum.land = 20.0;
    problem.minimum.zone_margin = 0.0;
    let drawn = past(None, &problem);
    assert!(!drawn.check.clear);
    assert_eq!(drawn.warnings, []);
    let passage = past(Some(LegSet::Passage), &problem);
    assert!(passage.check.clear, "{:?}", passage.check);
    assert!(!passage.warnings.is_empty());
    assert!(passage.warnings.iter().all(|w| w.kind == FindingKind::Land));
    // Within the minimum, only a leg that says it is below it is clear.
    problem.minimum.land = 40.0;
    assert!(!past(Some(LegSet::Passage), &problem).check.clear);
    assert!(past(Some(LegSet::BelowMinimum), &problem).check.clear);
}

// Criterion 6: a leg does not get close quarters by saying so.
#[test]
fn close_quarters_are_only_near_an_end() {
    let mut problem = by_day();
    problem.minimum.land = 40.0;
    problem.close.margins.land = 0.5;
    problem.close.margins.zone_margin = 0.0;
    // The one leg runs 2,000 m, so no end has both its points within close quarters of 50 m.
    let far = past(Some(LegSet::CloseQuarters), &problem);
    assert_eq!(
        far.legs.first().and_then(|leg| leg.set),
        Some(LegSet::Passage)
    );
    assert!(!far.check.clear);
    problem.close.length = 2_000.0;
    let near: Vec<CheckedLeg> = past(Some(LegSet::CloseQuarters), &problem).legs;
    assert_eq!(
        near.first().and_then(|leg| leg.set),
        Some(LegSet::CloseQuarters)
    );
}

// SPEC-0203, criterion 14: what a client saves of a planned route has each leg's set and warnings.
#[test]
fn a_planned_route_is_kept_with_its_sets_and_warnings() {
    let (mut problem, chart) = walls(100.0);
    problem.minimum.land = 20.0;
    let Solved::Route {
        points,
        length,
        legs,
        check,
        warnings,
        cut_short,
    } = solve(&problem, &chart, &Kept::default(), &|| None).unwrap()
    else {
        panic!("no route");
    };
    let planned = PlannedRoute {
        points,
        length,
        cut_short,
        checked: CheckedRoute {
            profile: profile(),
            legs,
            check,
            warnings,
            water: Vec::new(),
        },
    };
    let kept = planned.route_points();
    assert_eq!(kept.len(), planned.points.len());
    assert_eq!(kept.first().and_then(|point| point.margins.clone()), None);
    let counted: usize = kept
        .iter()
        .filter_map(|point| point.margins.as_ref())
        .map(|margins| margins.warnings.len())
        .sum();
    assert!(counted > 0);
    assert_eq!(counted, planned.checked.warnings.len());
    for (index, point) in kept.iter().enumerate().skip(1) {
        let margins = point.margins.as_ref().unwrap();
        assert_eq!(Some(margins.set), planned.points[index].set);
        for (kept, found) in margins.warnings.iter().zip(
            planned
                .checked
                .warnings
                .iter()
                .filter(|found| found.leg == index - 1),
        ) {
            assert_eq!(
                (&kept.kind, kept.position, kept.distance),
                (&found.kind, found.position, found.distance)
            );
        }
    }
}

fn profile() -> RoutingProfile {
    crate::profile::standard()
}
