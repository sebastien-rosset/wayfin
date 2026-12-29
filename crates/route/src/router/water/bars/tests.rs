//! The things that a leg is tested against.

use chart::pieces::{Point, Shape};
use chart::plane::Xy;
use geodesy::Position;
use proptest::prelude::*;

use super::super::{Bar, Bounds};
use super::*;

/// A thing in the box from the first place to the second, each longitude and latitude in degrees,
/// named by its number.
fn thing(number: usize, low: (f64, f64), high: (f64, f64)) -> Barrier {
    let point = |(longitude, latitude): (f64, f64)| Point {
        longitude: (longitude * 1e7).round() as i32,
        latitude: (latitude * 1e7).round() as i32,
    };
    let shape = Shape::Line(vec![point(low), point(high)]);
    Barrier {
        cell: number.to_string(),
        bar: Bar::Prohibited,
        bounds: Bounds::of(&shape),
        shape,
    }
}

/// A leg from one place to the other, with the plane at its start.
fn leg(from: (f64, f64), to: (f64, f64)) -> (Plane, Span) {
    let at = |(longitude, latitude)| Position::from_degrees(latitude, longitude).unwrap();
    let plane = Plane::at(at(from));
    let to = plane.xy(Point::new(at(to)));
    let leg = Span::of([Xy { x: 0.0, y: 0.0 }, to].into_iter());
    (plane, leg)
}

/// The numbers of the things that are given to the test.
fn given(bars: &Bars, plane: &Plane, leg: Span, reach: f64) -> Vec<usize> {
    let mut given = Vec::new();
    let found = bars.any(plane, leg, reach, |thing| {
        given.push(thing.cell.parse().unwrap());
        false
    });
    assert!(!found);
    given.sort_unstable();
    given
}

/// A thousand small things over 1° by 1° from 10° E 50° N.
fn scattered() -> Vec<Barrier> {
    (0..1000_u32)
        .map(|n| {
            let (east, north) = (f64::from(n % 40) * 0.025, f64::from(n / 40) * 0.04);
            let low = (10.0 + east, 50.0 + north);
            thing(n as usize, low, (low.0 + 0.001, low.1 + 0.001))
        })
        .collect()
}

/// SPEC-0199, criterion 19: a short leg is tested against what is near it, not against all.
#[test]
fn a_leg_is_tested_against_what_is_near_it() {
    let bars = Bars::new(scattered());
    let (plane, span) = leg((10.0, 50.0), (10.002, 50.002));
    let given = given(&bars, &plane, span, 100.0);
    assert!(given.contains(&0), "{given:?}");
    assert!(given.len() <= 4, "{given:?}");
}

/// SPEC-0199, criterion 19: a thing many miles across is found wherever the leg is in it.
#[test]
fn a_thing_many_miles_across_is_found() {
    let mut all = scattered();
    all.push(thing(1000, (9.0, 49.0), (12.0, 52.0)));
    let bars = Bars::new(all);
    let (plane, span) = leg((10.5, 50.5), (10.501, 50.501));
    assert!(given(&bars, &plane, span, 100.0).contains(&1000));
}

/// SPEC-0199, criterion 19: the 180th meridian is no edge.
#[test]
fn a_thing_on_the_other_side_of_the_180th_meridian_is_found() {
    let mut all = scattered();
    all.push(thing(1000, (-179.9999, 0.0), (-179.9998, 0.0001)));
    all.push(thing(1001, (179.9998, 0.0), (179.9999, 0.0001)));
    let bars = Bars::new(all);
    for from in [179.9999, -179.9999] {
        let (plane, span) = leg((from, 0.0), (-from, 0.0));
        let given = given(&bars, &plane, span, 100.0);
        // The two beside the meridian, and none of those half the world away.
        assert_eq!(given, [1000, 1001]);
    }
}

fn place() -> impl Strategy<Value = (f64, f64)> {
    (10.0..10.2_f64, 50.0..50.2_f64)
}

proptest! {
    /// SPEC-0199, criterion 19: every thing whose box is in reach of the leg is given, once.
    #[test]
    fn what_is_in_reach_is_given_once(
        boxes in prop::collection::vec((place(), 0.0..0.3_f64, 0.0..0.3_f64), 1..60),
        (from, to) in (place(), place()),
        reach in 0.0..2000.0_f64,
    ) {
        // Cubed, so that most are small and a few are wide.
        let mut things: Vec<Barrier> = boxes
            .iter()
            .enumerate()
            .map(|(n, &(low, wide, high))| {
                thing(n, low, (low.0 + wide.powi(3), low.1 + high.powi(3)))
            })
            .collect();
        // Enough far off that the squares are looked at, not all the things.
        let far = things.len();
        things.extend((far..far + 2000).map(|n| thing(n, (20.0, 50.0), (20.001, 50.001))));
        let (plane, span) = leg(from, to);
        let near: Vec<usize> = things
            .iter()
            .enumerate()
            .filter(|(_, thing)| thing.bounds.near(&plane, span, reach))
            .map(|(n, _)| n)
            .collect();
        let bars = Bars::new(things);
        let given = given(&bars, &plane, span, reach);
        prop_assert!(given.windows(2).all(|pair| pair[0] != pair[1]), "{:?}", given);
        for n in near {
            prop_assert!(given.contains(&n), "{} not in {:?}", n, given);
        }
    }
}

/// SPEC-0199, criterion 19: how many squares a box covers decides how it is found.
#[test]
fn the_squares_of_a_box_are_counted_with_both_ends() {
    assert_eq!(count((3, 5), (3, 5)), 1);
    assert_eq!(count((-1, 2), (0, 4)), 6);
}
