//! SPEC-0202, criteria 10 to 13.

use chart::model::{Code, Feature};

use super::super::tests::build::{CONNECTED, CellFile, EDGE, Feature as Built, ISOLATED};
use super::super::{Read, Warning, read_cell};
use super::{Depth, Geometry, Over, apart, areas, bounds, cross, length, meets, point};
use chart::pieces::{Bounds, Point, Shape};

const OBSTRN: u16 = 86;
const UWTROC: u16 = 153;
const WRECKS: u16 = 159;
const DEPARE: u16 = 42;
const UNSARE: u16 = 154;

const CATOBS: u16 = 42;
const CATWRK: u16 = 71;
const EXPSOU: u16 = 93;
const HEIGHT: u16 = 95;
const DRVAL1: u16 = 87;
const VALSOU: u16 = 179;
const WATLEV: u16 = 187;

type Written = &'static [(u16, &'static str)];

/// An area of the class over the square from `west` to `east`, its edges numbered from `id`.
fn area(cell: &mut CellFile, id: u32, west: f64, east: f64, class: u16, written: Written) {
    let (a, b) = (10 * id, 10 * id + 1);
    cell.node(CONNECTED, a, 48.0, west);
    cell.node(CONNECTED, b, 48.1, east);
    cell.edge(a, a, b, &[(48.0, east)]);
    cell.edge(b, b, a, &[(48.1, west)]);
    cell.feature(Built {
        primitive: 3,
        class,
        attributes: written.to_vec(),
        spatial: vec![(EDGE, a, 1, 1, 2), (EDGE, b, 1, 1, 2)],
        ..Built::default()
    });
}

/// A point of the class at this longitude.
fn hazard(cell: &mut CellFile, longitude: f64, class: u16, written: Written) {
    cell.node(ISOLATED, 900, 48.05, longitude);
    cell.feature(Built {
        primitive: 1,
        class,
        attributes: written.to_vec(),
        spatial: vec![(ISOLATED, 900, 255, 255, 255)],
        ..Built::default()
    });
}

/// The surrounding depth and the default clearance depth of the last feature.
fn derived(cell: &CellFile) -> (Option<String>, Option<String>) {
    let read: Read = read_cell(&cell.bytes(), None, &[]).unwrap();
    of(read.cell.features().last().unwrap())
}

fn of(feature: &Feature) -> (Option<String>, Option<String>) {
    let text = |name: &str| {
        feature
            .attributes
            .iter()
            .find(|a| matches!(&a.code, Code::Name(n) if &**n == name))
            .map(|a| a.text.clone())
    };
    (text("surroundingDepth"), text("defaultClearanceDepth"))
}

fn pair(surrounding: &str, clearance: &str) -> (Option<String>, Option<String>) {
    let given = |text: &str| (!text.is_empty()).then(|| text.to_owned());
    (given(surrounding), given(clearance))
}

/// One hazard in one depth area from 5.4 m.
fn in_water(class: u16, written: Written) -> (Option<String>, Option<String>) {
    let mut cell = CellFile::default();
    area(&mut cell, 1, -123.0, -122.9, DEPARE, &[(DRVAL1, "5.4")]);
    hazard(&mut cell, -122.95, class, written);
    derived(&cell)
}

#[test]
fn a_hazard_has_the_depth_around_it_and_a_clearance_only_where_its_depth_is_unknown() {
    // Criteria 10 and 11.
    for (class, written, clearance) in [
        (UWTROC, &[(VALSOU, "2")][..], ""),
        (UWTROC, &[(EXPSOU, "1"), (WATLEV, "3")], "5.4"),
        (UWTROC, &[(WATLEV, "3")], "0.1"),
        (UWTROC, &[(WATLEV, "5")], "0"),
        (UWTROC, &[(WATLEV, "4")], "-15"),
        (UWTROC, &[], "-15"),
        (OBSTRN, &[(HEIGHT, "1"), (WATLEV, "2")], ""),
        (OBSTRN, &[(WATLEV, "2")], ""),
        (OBSTRN, &[(CATOBS, "6")], "0.1"),
        (OBSTRN, &[(EXPSOU, "3"), (WATLEV, "3")], "5.4"),
        (OBSTRN, &[(CATOBS, "1"), (WATLEV, "3")], "0.1"),
        (OBSTRN, &[(WATLEV, "5")], "0"),
        (OBSTRN, &[], "-15"),
        (WRECKS, &[(CATWRK, "1")], "20.1"),
        (WRECKS, &[(CATWRK, "2"), (WATLEV, "3")], "-15"),
        (WRECKS, &[(WATLEV, "3")], "0"),
        (WRECKS, &[(WATLEV, "4")], "-15"),
        (WRECKS, &[(EXPSOU, "1"), (WATLEV, "3")], "5.4"),
        (WRECKS, &[(HEIGHT, "3"), (CATWRK, "5")], ""),
    ] {
        assert_eq!(
            in_water(class, written),
            pair("5.4", clearance),
            "{class} {written:?}"
        );
    }
}

#[test]
fn a_wreck_not_dangerous_to_shipping_in_very_deep_water_clears_66_metres_less_than_it() {
    // Criterion 11.
    let mut cell = CellFile::default();
    area(&mut cell, 1, -123.0, -122.9, DEPARE, &[(DRVAL1, "100")]);
    hazard(&mut cell, -122.95, WRECKS, &[(CATWRK, "1")]);
    assert_eq!(derived(&cell), pair("100", "34"));
}

#[test]
fn across_two_areas_the_deeper_surrounds_and_the_shoaler_bounds() {
    // Criterion 12: a line obstruction from one depth area into the next.
    let mut cell = CellFile::default();
    area(&mut cell, 1, -123.0, -122.9, DEPARE, &[(DRVAL1, "5")]);
    area(&mut cell, 2, -122.9, -122.8, DEPARE, &[(DRVAL1, "10")]);
    cell.node(CONNECTED, 900, 48.05, -122.95);
    cell.node(CONNECTED, 901, 48.05, -122.85);
    cell.edge(900, 900, 901, &[]);
    cell.feature(Built {
        primitive: 2,
        class: OBSTRN,
        attributes: vec![(EXPSOU, "1"), (WATLEV, "3")],
        spatial: vec![(EDGE, 900, 1, 255, 255)],
        ..Built::default()
    });
    assert_eq!(derived(&cell), pair("10", "5"));
}

#[test]
fn where_the_depth_is_not_known_the_rules_for_unknown_water_apply() {
    // Criterion 13.
    let in_area = |class, written: Written, hazard_class, attributes: Written| {
        let mut cell = CellFile::default();
        area(&mut cell, 1, -123.0, -122.9, class, written);
        hazard(&mut cell, -122.95, hazard_class, attributes);
        derived(&cell)
    };
    let exposed: Written = &[(EXPSOU, "1"), (WATLEV, "3")];
    // Unsurveyed: the depth around is 0, and no depth bounds the clearance.
    assert_eq!(in_area(UNSARE, &[], UWTROC, exposed), pair("0", "0.1"));
    assert_eq!(
        in_area(UNSARE, &[], WRECKS, &[(CATWRK, "1")]),
        pair("0", "20.1")
    );
    // A depth area that states no depth.
    assert_eq!(in_area(DEPARE, &[], UWTROC, exposed), pair("", "0.1"));
    // Outside every depth area nothing is derived.
    let mut cell = CellFile::default();
    area(&mut cell, 1, -123.0, -122.9, DEPARE, &[(DRVAL1, "5")]);
    hazard(&mut cell, -122.5, UWTROC, exposed);
    assert_eq!(derived(&cell), pair("", ""));
}

#[test]
fn other_features_are_given_no_depths() {
    // Criterion 10.
    let mut cell = CellFile::default();
    area(&mut cell, 1, -123.0, -122.9, DEPARE, &[(DRVAL1, "5")]);
    hazard(&mut cell, -122.95, 17, &[]);
    let read = read_cell(&cell.bytes(), None, &[]).unwrap();
    assert!(read.cell.features().iter().all(|f| of(f) == (None, None)));
    assert!(
        !read
            .warnings
            .iter()
            .any(|w| matches!(w, Warning::NotDerived { .. }))
    );
}

#[test]
fn past_the_most_work_for_a_cell_the_rest_are_given_no_depths() {
    // Criterion 13.
    let mut cell = CellFile::default();
    area(&mut cell, 1, -123.0, -122.9, DEPARE, &[(DRVAL1, "5")]);
    hazard(&mut cell, -122.95, UWTROC, &[]);
    let read = read_cell(&cell.bytes(), None, &[]).unwrap();
    // Too little work, and more areas than may be held.
    for (work, held) in [(0, super::HELD), (super::WORK, 3)] {
        let (added, left) = super::depths_within(&read.cell, work, held);
        assert!(added.is_empty());
        assert_eq!(left, 1);
    }
}

#[test]
fn what_the_tables_have_no_row_for_takes_the_most_cautious_value() {
    // Criteria 11 and 13.
    let unsurveyed = |class, written: Written| {
        let mut cell = CellFile::default();
        area(&mut cell, 1, -123.0, -122.9, UNSARE, &[]);
        hazard(&mut cell, -122.95, class, written);
        derived(&cell).1
    };
    let given = |text: &str| Some(text.to_owned());
    assert_eq!(
        unsurveyed(WRECKS, &[(CATWRK, "1"), (WATLEV, "1")]),
        given("-15")
    );
    assert_eq!(unsurveyed(OBSTRN, &[(WATLEV, "2")]), given("-15"));
    // A rock that is said to be dry, with no height to say by how much.
    assert_eq!(in_water(UWTROC, &[(WATLEV, "1")]).1, given("-15"));
    // A category that is there and unknown is not the same as none.
    assert_eq!(
        in_water(WRECKS, &[(CATWRK, ""), (WATLEV, "3")]).1,
        given("-15")
    );
}

#[test]
fn a_line_that_only_touches_an_area_meets_it() {
    // Criterion 12: through two corners, and along a side.
    for (from, to) in [
        ((47.9, -123.1), (48.2, -122.8)),
        ((48.0, -123.1), (48.0, -122.8)),
    ] {
        let mut cell = CellFile::default();
        area(&mut cell, 1, -123.0, -122.9, DEPARE, &[(DRVAL1, "5")]);
        cell.node(CONNECTED, 900, from.0, from.1);
        cell.node(CONNECTED, 901, to.0, to.1);
        cell.edge(900, 900, 901, &[]);
        cell.feature(Built {
            primitive: 2,
            class: OBSTRN,
            attributes: vec![(EXPSOU, "1"), (WATLEV, "3")],
            spatial: vec![(EDGE, 900, 1, 255, 255)],
            ..Built::default()
        });
        assert_eq!(derived(&cell), pair("5", "5"), "{from:?} {to:?}");
    }
}

fn at(longitude: i32, latitude: i32) -> Point {
    Point {
        longitude,
        latitude,
    }
}

/// A star of many points about a place west of and south of zero, with a square hole in it.
fn star() -> Vec<Vec<Point>> {
    let centre = (-5_000.0, -3_000.0);
    let outer = (0..200)
        .map(|i| {
            let angle = f64::from(i) * std::f64::consts::TAU / 200.0;
            let radius = if i % 2 == 0 { 1_000.0 } else { 400.0 };
            at(
                (centre.0 + radius * angle.cos()).round() as i32,
                (centre.1 + radius * angle.sin()).round() as i32,
            )
        })
        .collect();
    let hole = vec![
        at(-5_100, -3_100),
        at(-4_900, -3_100),
        at(-4_900, -2_900),
        at(-5_100, -2_900),
    ];
    vec![outer, hole]
}

fn over(rings: &[Vec<Point>]) -> Over {
    Over::new(bounds(rings).unwrap(), rings, Depth::From(1.0), u64::MAX).unwrap()
}

fn edges(rings: &[Vec<Point>]) -> impl Iterator<Item = (Point, Point)> {
    rings
        .iter()
        .flat_map(|ring| (0..ring.len()).map(|i| (ring[i], ring[(i + 1) % ring.len()])))
}

/// Whether the place is in the rings or on them, by walking every edge.
fn plainly_covers(rings: &[Vec<Point>], p: Point) -> bool {
    let mut inside = false;
    for (a, b) in edges(rings) {
        if cross(p, p, a, b) {
            return true;
        }
        let (x, y) = (f64::from(p.longitude), f64::from(p.latitude));
        let (ax, ay) = (f64::from(a.longitude), f64::from(a.latitude));
        let (bx, by) = (f64::from(b.longitude), f64::from(b.latitude));
        if (ay > y) != (by > y) && x < ax + (y - ay) / (by - ay) * (bx - ax) {
            inside = !inside;
        }
    }
    inside
}

#[test]
fn an_area_cut_into_strips_answers_as_all_its_edges_would() {
    // Criterion 12.
    let rings = star();
    let area = over(&rings);
    let mut seen = [0; 2];
    for x in (-6_100..=-3_900).step_by(37) {
        for y in (-4_100..=-1_900).step_by(41) {
            let p = at(x, y);
            let (met, cost) = area.covers(p);
            assert_eq!(met, plainly_covers(&rings, p), "{p:?}");
            // Only the edges near the latitude are looked at.
            assert!(cost < 120, "{p:?} {cost}");
            seen[usize::from(met)] += 1;
            for q in [at(x + 90, y + 13), at(x - 7, y - 150), at(x + 400, y)] {
                let plain = edges(&rings).any(|(a, b)| cross(p, q, a, b));
                assert_eq!(area.crossed(p, q).0, plain, "{p:?} {q:?}");
            }
        }
    }
    assert!(seen[0] > 100 && seen[1] > 100, "{seen:?}");
    // Each vertex and the ends of the box are on it.
    for (a, _) in edges(&rings) {
        assert!(area.covers(a).0, "{a:?}");
    }
}

#[test]
fn segments_that_cross_touch_or_overlap_meet() {
    // Criterion 12.
    let meet = |a: (i32, i32), b: (i32, i32), c: (i32, i32), d: (i32, i32)| {
        let p = |(x, y)| at(x, y);
        let one = cross(p(a), p(b), p(c), p(d));
        assert_eq!(one, cross(p(c), p(d), p(a), p(b)));
        assert_eq!(one, cross(p(b), p(a), p(d), p(c)));
        one
    };
    // Crossing, and the same lines cut short on each side.
    assert!(meet((0, 0), (10, 10), (0, 10), (10, 0)));
    assert!(!meet((0, 0), (4, 4), (0, 10), (10, 0)));
    assert!(!meet((6, 6), (10, 10), (0, 10), (10, 0)));
    assert!(!meet((0, 0), (10, 10), (0, 10), (4, 6)));
    assert!(!meet((0, 0), (10, 10), (6, 4), (10, 0)));
    // Ending on the other.
    assert!(meet((0, 0), (10, 10), (5, 5), (9, 0)));
    assert!(meet((0, 0), (10, 10), (9, 0), (5, 5)));
    // In one line: overlapping, touching at an end, and apart along it either way.
    assert!(meet((0, 0), (10, 0), (5, 0), (15, 0)));
    assert!(meet((0, 0), (10, 0), (10, 0), (15, 0)));
    assert!(!meet((0, 0), (10, 0), (11, 0), (15, 0)));
    assert!(!meet((0, 0), (0, 10), (0, 11), (0, 15)));
    // Side by side.
    assert!(!meet((0, 0), (10, 0), (0, 1), (10, 1)));
}

#[test]
fn boxes_are_apart_only_when_something_is_between_them() {
    // Criterion 12.
    let square = |west, south| Bounds {
        west,
        south,
        east: west + 10,
        north: south + 10,
    };
    let here = square(0, 0);
    for (west, south) in [(0, 0), (10, 0), (-10, 0), (0, 10), (0, -10), (10, 10)] {
        assert!(!apart(here, square(west, south)), "{west} {south}");
    }
    for (west, south) in [(11, 0), (-11, 0), (0, 11), (0, -11)] {
        assert!(apart(here, square(west, south)), "{west} {south}");
        assert!(apart(square(west, south), here), "{west} {south}");
    }
    let one = point(at(3, 4));
    assert_eq!((one.west, one.east, one.south, one.north), (3, 3, 4, 4));
}

/// The square from 0 to 100.
fn box_at(west: i32, south: i32, side: i32) -> Vec<Point> {
    vec![
        at(west, south),
        at(west + side, south),
        at(west + side, south + side),
        at(west, south + side),
    ]
}

#[test]
fn each_shape_of_a_hazard_meets_an_area_it_touches_and_no_other() {
    // Criteria 12 and 13.
    let area = over(&[box_at(0, 0, 100)]);
    let cases = [
        (Shape::Point(at(50, 50)), true),
        (Shape::Point(at(150, 50)), false),
        (Shape::Line(vec![at(-10, 50), at(110, 50)]), true),
        (Shape::Line(vec![at(-10, 110), at(110, 110)]), false),
        // A line is not closed: these ends would cross the area if joined.
        (
            Shape::Line(vec![at(-10, 50), at(-10, 120), at(110, 120), at(110, 50)]),
            false,
        ),
        (Shape::Area(vec![box_at(-50, -50, 300)]), true),
        (Shape::Area(vec![box_at(200, 200, 50)]), false),
        // Around it, with it in a hole.
        (
            Shape::Area(vec![box_at(-50, -50, 300), box_at(-20, -20, 140)]),
            false,
        ),
        // Closed by its last side, which alone crosses.
        (
            Shape::Area(vec![vec![
                at(-20, 50),
                at(-20, 200),
                at(200, 200),
                at(200, 50),
            ]]),
            true,
        ),
        (Shape::Soundings(Vec::new()), false),
    ];
    for (shape, meets_it) in cases {
        let mut work = u64::MAX;
        assert_eq!(meets(&area, &shape, &mut work), Some(meets_it), "{shape:?}");
        // With one less than what it cost, the answer is not given.
        let spent = u64::MAX - work;
        if spent > 0 {
            let mut enough = spent;
            assert_eq!(meets(&area, &shape, &mut enough), Some(meets_it));
            assert_eq!(enough, 0);
            assert_eq!(meets(&area, &shape, &mut (spent - 1)), None, "{shape:?}");
        }
    }
    // Looking inside an area of the hazard costs its positions for each corner within its box.
    let mut work = u64::MAX;
    meets(&area, &Shape::Area(vec![box_at(-50, -50, 300)]), &mut work);
    let around = u64::MAX - work;
    assert!(around < 40, "{around}");
}

#[test]
fn what_is_held_for_the_depth_areas_is_counted() {
    // Criterion 13.
    let mut file = CellFile::default();
    area(&mut file, 1, -123.0, -122.9, DEPARE, &[(DRVAL1, "5")]);
    let read = read_cell(&file.bytes(), None, &[]).unwrap();
    let geometry = &read.cell.features()[0].geometry;
    // Two edges of one position between their ends.
    assert_eq!(length(&read.cell, geometry), 6);
    let Geometry::Area { outer, .. } = geometry else {
        panic!();
    };
    assert_eq!(
        length(
            &read.cell,
            &Geometry::Lines(vec![outer.clone(), outer.clone()])
        ),
        12
    );
    // Six positions, and four edges in one strip.
    assert!(areas(&read.cell, 10).is_some_and(|a| a.len() == 1));
    assert!(areas(&read.cell, 9).is_none());
    // Two areas: what one holds is taken from what is left for the next.
    area(&mut file, 2, -122.8, -122.7, DEPARE, &[(DRVAL1, "5")]);
    let read = read_cell(&file.bytes(), None, &[]).unwrap();
    assert!(areas(&read.cell, 20).is_some_and(|a| a.len() == 2));
    assert!(areas(&read.cell, 19).is_none());
}

#[test]
fn an_area_across_the_180th_meridian_covers_its_own_side_only() {
    // Criterion 12.
    let mut file = CellFile::default();
    area(&mut file, 1, 179.9, -179.9, DEPARE, &[(DRVAL1, "7")]);
    for (longitude, depth) in [(179.95, "7"), (-179.95, "7"), (0.0, ""), (179.8, "")] {
        let mut cell = file.clone();
        hazard(&mut cell, longitude, UWTROC, &[(WATLEV, "3")]);
        assert_eq!(derived(&cell).0.unwrap_or_default(), depth, "{longitude}");
    }
}
