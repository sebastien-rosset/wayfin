//! SPEC-0195: the flat map, the grids and the mesh's cutting, against plain working out.

use geodesy::geodesic;
use spade::{Point2, Triangulation};

use super::super::flat::{Flat, Xy, clip};
use super::super::mesh::{triangulate, uncrossed};
use super::*;
use crate::plane::point_to_edge;

fn xy(x: f64, y: f64) -> Xy {
    Xy { x, y }
}

fn area(south: f64, north: f64, west: f64, east: f64) -> Area {
    Area {
        south,
        north,
        west,
        east,
    }
}

#[test]
fn only_an_area_of_the_earth_and_of_three_degrees_has_a_map() {
    // Criterion 9.
    for good in [
        area(0.0, 3.0, 0.0, 3.0),
        area(-90.0, -87.0, 178.0, -179.0),
        area(87.0, 90.0, 0.0, 1.0),
        area(10.0, 10.0, 0.0, 0.0),
    ] {
        assert!(Flat::over(&good).is_some(), "{good:?}");
    }
    for bad in [
        area(1.0, 0.0, 0.0, 1.0),
        area(0.0, 3.1, 0.0, 1.0),
        area(0.0, 1.0, 0.0, 3.1),
        area(-91.0, -89.0, 0.0, 1.0),
        area(89.0, 91.0, 0.0, 1.0),
        area(0.0, 1.0, -181.0, -179.0),
        area(0.0, 1.0, 179.0, 181.0),
        area(f64::NAN, 1.0, 0.0, 1.0),
    ] {
        assert!(Flat::over(&bad).is_none(), "{bad:?}");
    }
}

/// The geodesic length of a thousandth of a degree east or north from a latitude.
fn step(latitude: f64, east: bool) -> f64 {
    let from = Position::from_degrees(latitude, 10.0).unwrap();
    let to = if east {
        Position::from_degrees(latitude, 10.001)
    } else {
        Position::from_degrees(latitude + 0.001, 10.0)
    };
    geodesic::inverse(from, to.unwrap()).distance.metres()
}

#[test]
fn the_scales_are_the_least_within_a_tenth_of_a_degree_of_the_area() {
    // Criterion 3: east at the latitude farthest from the equator, north at the nearest.
    for (south, north, far, near) in [
        (50.0, 51.0, 51.1, 49.9),
        (-51.0, -50.0, 51.1, 49.9),
        (-0.5, 1.0, 1.1, 0.0),
    ] {
        let flat = Flat::over(&area(south, north, 10.0, 11.0)).unwrap();
        let at = flat.xy(Position::from_degrees(south + 0.001, 10.001).unwrap());
        assert!((at.x / step(far, true) - 1.0).abs() < 1e-6, "{south}");
        assert!((at.y / step(near, false) - 1.0).abs() < 2e-5, "{south}");
        let [west, east, bottom, top] = flat.area();
        assert_eq!((west, bottom), (0.0, 0.0));
        assert!((east / at.x - 1000.0).abs() < 1e-6);
        assert!((top / at.y - (north - south) * 1000.0).abs() < 1e-6);
        let kept = flat.kept();
        let (margin_x, margin_y) = (at.x * 100.0, at.y * 100.0);
        for (value, expected) in
            kept.into_iter()
                .zip([-margin_x, east + margin_x, -margin_y, top + margin_y])
        {
            assert!((value - expected).abs() < 1e-6, "{kept:?}");
        }
    }
}

#[test]
fn places_go_there_and_back_across_180() {
    let flat = Flat::over(&area(10.0, 11.0, 179.0, -179.0)).unwrap();
    for longitude in [179.5, -179.5, 178.0] {
        let position = Position::from_degrees(10.5, longitude).unwrap();
        let back = flat.back(flat.xy(position)).unwrap();
        assert!((back.longitude_degrees() - longitude).abs() < 1e-9);
        assert!((back.latitude_degrees() - 10.5).abs() < 1e-9);
    }
    let unit = |longitude: f64| Point {
        longitude: (longitude * 1e7).round() as i32,
        latitude: 105_000_000,
    };
    let east = flat.xy(Position::from_degrees(10.5, -179.5).unwrap()).x;
    let line = flat.line(&[unit(179.5), unit(-179.5), unit(179.5)]);
    assert!((line[1].x - east).abs() < 1e-6);
    assert!((line[2].x - line[0].x).abs() < 1e-6 && line[0].x < line[1].x);
}

#[test]
fn an_edge_is_clipped_to_the_box() {
    let box_of = [0.0, 10.0, 0.0, 20.0];
    let clipped = |a, b| clip(a, b, box_of);
    assert_eq!(
        clipped(xy(-10.0, 5.0), xy(30.0, 5.0)),
        Some((xy(0.0, 5.0), xy(10.0, 5.0)))
    );
    assert_eq!(
        clipped(xy(5.0, 40.0), xy(5.0, -40.0)),
        Some((xy(5.0, 20.0), xy(5.0, 0.0)))
    );
    assert_eq!(
        clipped(xy(-5.0, -5.0), xy(5.0, 5.0)),
        Some((xy(0.0, 0.0), xy(5.0, 5.0)))
    );
    assert_eq!(
        clipped(xy(1.0, 2.0), xy(3.0, 4.0)),
        Some((xy(1.0, 2.0), xy(3.0, 4.0)))
    );
    for (a, b) in [
        (xy(-1.0, 0.0), xy(-1.0, 9.0)),
        (xy(11.0, 0.0), xy(11.0, 9.0)),
        (xy(0.0, -1.0), xy(9.0, -1.0)),
        (xy(0.0, 21.0), xy(9.0, 21.0)),
        (xy(-9.0, 15.0), xy(5.0, 29.0)),
    ] {
        assert_eq!(clipped(a, b), None, "{a:?} {b:?}");
    }
    // Along a side and on a corner it is kept.
    assert!(clipped(xy(0.0, 1.0), xy(0.0, 2.0)).is_some());
    assert!(clipped(xy(10.0, 20.0), xy(11.0, 21.0)).is_some());
}

/// SPEC-0195, criterion 9: a part of an edge never reaches out of the box, so the squares it is
/// listed in are those of the box at most, however far off its ends are.
#[test]
fn a_clipped_edge_stays_in_the_box_however_far_it_reaches() {
    let box_of = [0.0, 10.0, 0.0, 10.0];
    let within = |v: f64| (0.0..=10.0).contains(&v);
    for far in [1e17, 3e17, 1e18] {
        for near in 0..100 {
            let near = f64::from(near);
            let (a, b) = (xy(-far, -far), xy(near, near));
            for (from, to) in [(a, b), (b, a)] {
                let Some((from, to)) = clip(from, to, box_of) else {
                    continue;
                };
                for end in [from, to] {
                    assert!(within(end.x) && within(end.y), "{far} {near} {end:?}");
                }
            }
        }
    }
}

#[test]
fn boundaries_are_cut_where_they_cross_and_into_short_pieces() {
    let parts = uncrossed(&[
        (xy(0.0, 0.0), xy(100.0, 100.0)),
        (xy(0.0, 100.0), xy(100.0, 0.0)),
    ])
    .unwrap();
    assert_eq!(parts.len(), 4);
    assert_eq!(parts[0], (xy(0.0, 0.0), xy(50.0, 50.0)));
    assert_eq!(parts[3], (xy(50.0, 50.0), xy(100.0, 0.0)));
    // Touching at an end is no crossing; 1200 m is three pieces of 400.
    let parts = uncrossed(&[
        (xy(0.0, 0.0), xy(1200.0, 0.0)),
        (xy(0.0, 0.0), xy(0.0, 100.0)),
    ])
    .unwrap();
    assert_eq!(parts.len(), 4);
    assert_eq!(parts[1], (xy(400.0, 0.0), xy(800.0, 0.0)));
    // A crossing far from both ends of long boundaries, in one square of many.
    let parts = uncrossed(&[
        (xy(0.0, 50.0), xy(1000.0, 50.0)),
        (xy(700.0, -300.0), xy(700.0, 300.0)),
    ])
    .unwrap();
    assert!(
        parts.iter().any(|&(_, to)| to == xy(700.0, 50.0)),
        "{parts:?}"
    );
}

#[test]
fn pieces_of_one_line_do_not_cross_apart_from_each_other() {
    let at = |t: f64| xy(t * 345.924_337_957_124_9, t * 330.200_504_490_113_7);
    for (a, b, c, d) in [(0.0, 1.0, 2.0, 3.0), (0.1, 0.7, 1.3, 2.9)] {
        assert_eq!(crate::plane::crossing(at(a), at(b), at(c), at(d)), None);
    }
}

#[test]
fn the_middle_of_a_triangle_is_the_mean_the_short_way_round() {
    let at = |latitude, longitude| Position::from_degrees(latitude, longitude).unwrap();
    for (corners, middle) in [
        ([at(1.0, 10.0), at(2.0, 13.0), at(6.0, 16.0)], at(3.0, 13.0)),
        (
            [at(0.0, 179.0), at(0.0, -179.0), at(3.0, -177.0)],
            at(1.0, -179.0),
        ),
    ] {
        let found = Triangle {
            corners,
            neighbours: [None; 3],
            water: Water::Land,
        }
        .middle();
        assert!((found.latitude_degrees() - middle.latitude_degrees()).abs() < 1e-9);
        assert!((found.longitude_degrees() - middle.longitude_degrees()).abs() < 1e-9);
    }
}

#[test]
fn marks_farther_apart_than_a_gate_are_none() {
    let buoy = |east: f64, north: f64, category| {
        thing("B", Class::LateralBuoy, Shape::Point(p(east, north))).lateral(category)
    };
    // About 355 m apart, far from the corner of the map.
    let index = build(&[buoy(80.0, 80.0, "1"), buoy(85.0, 80.0, "2")]);
    assert!(index.gates().is_empty());
    let index = build(&[buoy(80.0, 80.0, "1"), buoy(84.0, 80.0, "2")]);
    assert_eq!(index.gates().len(), 1);
}

#[test]
fn a_coarse_shoreline_is_left_out_only_under_finer_charts() {
    let line = Shape::Line(vec![p(0.0, 50.0), p(100.0, 50.0)]);
    let harbour = thing("B", Class::Coverage, square(30.0, 30.0, 60.0, 70.0))
        .values(|v| v.coverage_category = Value::Given(1));
    let index = build(&[covered("A"), harbour, thing("A", Class::Coastline, line)]);
    let near = |east: f64| {
        let here = at(east, 50.0);
        index.distance(here, here, Hazard::Land, 5.0)
    };
    // A thousandth of a degree east is some 71 m.
    for (east, kept) in [
        (10.0, true),
        (28.0, true),
        (33.0, false),
        (57.0, false),
        (62.0, true),
    ] {
        assert_eq!(near(east).is_some(), kept, "{east}");
    }
}

#[test]
fn a_coarse_area_is_as_near_as_the_finer_charts_edge_on_every_side() {
    // Criterion 4.
    let harbour = [
        thing("B", Class::Coverage, square(20.0, 20.0, 60.0, 60.0))
            .values(|v| v.coverage_category = Value::Given(1)),
        thing("B", Class::DepthArea, square(20.0, 20.0, 60.0, 60.0)).depth(10.0),
    ];
    let mut things = vec![
        covered("A"),
        thing("A", Class::Land, square(0.0, 0.0, 100.0, 100.0)),
    ];
    things.extend(harbour);
    let index = build(&things);
    let flat = Flat::over(&AREA).unwrap();
    let edge = |a: (f64, f64), b: (f64, f64)| (flat.xy(at(a.0, a.1)), flat.xy(at(b.0, b.1)));
    for (east, north, (a, b)) in [
        (22.0, 40.0, edge((20.0, 20.0), (20.0, 60.0))),
        (57.0, 40.0, edge((60.0, 20.0), (60.0, 60.0))),
        (40.0, 21.0, edge((20.0, 20.0), (60.0, 20.0))),
        (40.0, 59.0, edge((20.0, 60.0), (60.0, 60.0))),
    ] {
        let here = at(east, north);
        let found = index.distance(here, here, Hazard::Land, 1000.0).unwrap();
        let expected = point_to_edge(flat.xy(here), a, b);
        assert!(
            (found - expected).abs() < 1.0,
            "{east} {north} {found} {expected}"
        );
    }
    let middle = at(40.0, 40.0);
    assert_eq!(index.distance(middle, middle, Hazard::Land, 1000.0), None);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    /// Criterion 1: what the grid finds is what looking at every hazard finds.
    #[test]
    fn the_grid_misses_nothing(
        rocks in prop::collection::vec((0.0..100.0_f64, 0.0..100.0_f64), 1..12),
        ends in (0.0..100.0_f64, 0.0..100.0_f64, 0.0..100.0_f64, 0.0..100.0_f64),
        within in prop::sample::select(vec![5.0, 120.0, 499.0, 500.0, 1300.0, 3000.0]),
    ) {
        let things: Vec<Thing> = rocks
            .iter()
            .map(|&(e, n)| thing("B", Class::Pile, Shape::Point(p(e, n))))
            .collect();
        let index = build(&things);
        let flat = Flat::over(&AREA).unwrap();
        let stored = |e, n| flat.stored(p(e, n));
        let brute = |from: Xy, to: Xy| {
            rocks
                .iter()
                .map(|&(e, n)| point_to_edge(stored(e, n), from, to))
                .fold(f64::INFINITY, f64::min)
        };
        let (from, to) = (at(ends.0, ends.1), at(ends.2, ends.3));
        let expected = brute(flat.xy(from), flat.xy(to));
        let found = index.distance(from, to, Hazard::Structure, within);
        prop_assert_eq!(found.is_some(), expected <= within);
        if let Some(found) = found {
            prop_assert!((found - expected).abs() < 1e-6, "{} {}", found, expected);
        }
        let here = flat.xy(from);
        prop_assert_eq!(
            index.hazards.near(here, &[Hazard::Structure], within),
            brute(here, here) <= within
        );
    }

    /// Criterion 6: the pieces cross nowhere but at their ends.
    #[test]
    fn cut_boundaries_do_not_cross(
        lines in prop::collection::vec(
            (0..30_i32, 0..30_i32, 0..30_i32, 0..30_i32), 0..12),
    ) {
        let segments: Vec<(Xy, Xy)> = lines
            .iter()
            .map(|&(a, b, c, d)| {
                let at = |x: i32, y: i32| xy(f64::from(x) * 37.0, f64::from(y) * 37.0);
                (at(a, b), at(c, d))
            })
            .collect();
        let parts = uncrossed(&segments).unwrap();
        for (i, &(a, b)) in parts.iter().enumerate() {
            prop_assert!((b.x - a.x).hypot(b.y - a.y) <= 500.0 + 1e-6);
            for &(c, d) in parts.iter().skip(i + 1) {
                if let Some(t) = crate::plane::crossing(a, b, c, d) {
                    let at = crate::plane::between(a, b, t);
                    let at_an_end = [a, b, c, d]
                        .iter()
                        .any(|end| (end.x - at.x).hypot(end.y - at.y) < 0.02);
                    prop_assert!(at_an_end, "{:?} {:?}", (a, b), (c, d));
                }
            }
        }
    }
}

#[test]
fn a_piece_that_rounding_makes_cross_is_still_followed() {
    // SPEC-0195, criterion 10.
    // Cut where they cross and rounded to the centimetre, one piece of these three boundaries
    // crosses another.
    let segments = [
        (xy(0.08, 0.48), xy(0.82, 0.52)),
        (xy(0.04, 0.91), xy(0.52, 0.45)),
        (xy(0.74, 0.87), xy(0.32, 0.10)),
    ];
    let corners = [xy(-9.0, -9.0), xy(9.0, -9.0), xy(9.0, 9.0), xy(-9.0, 9.0)];
    let cdt = triangulate(&segments, corners).unwrap();
    // The vertex at a position, to the centimetre.
    let vertex = |at: Xy| {
        let snap = |value: f64| (value * 100.0).round() / 100.0;
        cdt.locate_vertex(Point2::new(snap(at.x), snap(at.y)))
            .unwrap()
            .fix()
    };
    for (a, b) in uncrossed(&segments).unwrap() {
        let (from, to) = (vertex(a), vertex(b));
        // Along edges of the mesh that are boundaries, without leaving the piece.
        let mut seen = vec![from];
        let mut next = vec![from];
        while let Some(here) = next.pop() {
            for edge in cdt.vertex(here).out_edges() {
                let there = edge.to();
                let at = xy(there.position().x, there.position().y);
                if edge.is_constraint_edge()
                    && point_to_edge(at, a, b) < 0.02
                    && !seen.contains(&there.fix())
                {
                    seen.push(there.fix());
                    next.push(there.fix());
                }
            }
        }
        assert!(seen.contains(&to), "{a:?} to {b:?}");
    }
}

#[test]
fn boundaries_too_long_to_compare_are_refused() {
    // Criterion 9: a boundary that would fill the memory with squares of the grid.
    let at = |x, y| Xy { x, y };
    let across = (at(0.0, 0.0), at(1e12, 1e12));
    assert!(uncrossed(&[across]).is_none());
    let up = (at(0.0, 0.0), at(0.0, 1e12));
    assert!(uncrossed(&[up]).is_none());
}

#[test]
fn long_slanting_boundaries_are_cut_where_they_cross() {
    // Criterion 7: only the squares along a boundary are searched, and the crossing is in one.
    let at = |x, y| Xy { x, y };
    let parts = uncrossed(&[
        (at(0.0, 0.0), at(300_000.0, 300_000.0)),
        (at(0.0, 300_000.0), at(300_000.0, 0.0)),
    ])
    .unwrap();
    let meeting = parts
        .iter()
        .flat_map(|&(a, b)| [a, b])
        .filter(|p| (p.x - 150_000.0).hypot(p.y - 150_000.0) < 0.01)
        .count();
    assert_eq!(meeting, 4);
}

#[test]
fn a_boundary_given_again_leaves_the_mesh_as_it_was() {
    // SPEC-0195, criterion 11. Areas that touch each give the boundary between them, one in each
    // direction. Given the other way round, this one was not cut where the second meets it, and
    // added a position of its own.
    let line = (xy(399.5345, 1553.066), xy(399.5345, 106.855));
    let back = (line.1, line.0);
    let meeting = (xy(309.5345, 860.865), xy(399.5345, 860.865));
    let corners = [
        xy(-9.0, -9.0),
        xy(999.0, -9.0),
        xy(999.0, 2999.0),
        xy(-9.0, 2999.0),
    ];
    let vertices = |segments: &[(Xy, Xy)]| triangulate(segments, corners).unwrap().num_vertices();
    assert_eq!(
        vertices(&[line, back, meeting, line]),
        vertices(&[line, meeting])
    );
}

#[test]
fn a_boundary_given_very_often_counts_once_towards_the_crowding() {
    // SPEC-0195, criteria 9 and 11: more than 5,000 boundaries in one square are refused.
    let line = (xy(10.0, 10.0), xy(20.0, 10.0));
    let segments: Vec<_> = (0..6000)
        .map(|i| if i % 2 == 0 { line } else { (line.1, line.0) })
        .collect();
    let corners = [xy(0.0, 0.0), xy(30.0, 0.0), xy(30.0, 30.0), xy(0.0, 30.0)];
    assert!(triangulate(&segments, corners).is_some());
}

#[test]
fn boundaries_close_together_are_not_one() {
    // SPEC-0195, criterion 11: only the same boundary, to the centimetre, is one.
    let corners = [xy(0.0, 0.0), xy(30.0, 0.0), xy(30.0, 30.0), xy(0.0, 30.0)];
    let vertices = |segments: &[(Xy, Xy)]| triangulate(segments, corners).unwrap().num_vertices();
    let across = |y| (xy(10.0, y), xy(20.0, y));
    let up = |x| (xy(x, 10.0), xy(x, 20.0));
    // Each boundary has two ends of its own, beside the four corners.
    assert_eq!(vertices(&[across(10.1), across(10.3)]), 8);
    assert_eq!(vertices(&[up(10.1), up(10.3)]), 8);
}
