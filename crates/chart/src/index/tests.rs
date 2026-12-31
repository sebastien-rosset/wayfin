//! SPEC-0195, criteria 1 to 9. "A" is a cell of usage 3, the others of usage 5.

use engine_api::{Area, ChartValue};
use geodesy::{Position, geodesic};
use proptest::prelude::*;

mod dredged;
mod geometry;

use super::*;
use crate::model::{Attribute, Code, FeatureId, Value, Values};
use crate::pieces::{Piece, Point};
use crate::record::Record;

struct Thing {
    cell: &'static str,
    class: Class,
    record: Record,
    pieces: Vec<Piece>,
}

fn thing(cell: &'static str, class: Class, shape: Shape) -> Thing {
    Thing {
        cell,
        class,
        record: Record {
            id: FeatureId {
                agency: 1,
                number: 1,
                subdivision: 0,
            },
            source: Code::Number(1),
            name: "".into(),
            values: Values::default(),
            attributes: Vec::new(),
            written: Vec::new(),
            links: Vec::new(),
            qualities: Vec::new(),
        },
        pieces: vec![Piece {
            shape,
            quality: Default::default(),
        }],
    }
}

impl Thing {
    fn values(mut self, set: impl FnOnce(&mut Values)) -> Self {
        set(&mut self.record.values);
        self
    }

    fn depth(self, metres: f64) -> Self {
        self.values(|v| {
            v.depth_from = Value::Given(metres);
            v.sounding_depth = Value::Given(metres);
        })
    }

    fn lateral(mut self, category: &str) -> Self {
        self.record.attributes.push(Attribute {
            code: s101(36),
            text: category.to_owned(),
            national: false,
        });
        self
    }
}

/// Degrees from 10° E and 50° N, in thousandths.
fn p(east: f64, north: f64) -> Point {
    Point {
        longitude: ((10.0 + east / 1000.0) * 1e7).round() as i32,
        latitude: ((50.0 + north / 1000.0) * 1e7).round() as i32,
    }
}

fn at(east: f64, north: f64) -> Position {
    let (longitude, latitude) = p(east, north).degrees();
    Position::from_degrees(latitude, longitude).unwrap()
}

fn square(west: f64, south: f64, east: f64, north: f64) -> Shape {
    Shape::Area(vec![vec![
        p(west, south),
        p(east, south),
        p(east, north),
        p(west, north),
    ]])
}

fn covered(cell: &'static str) -> Thing {
    thing(cell, Class::Coverage, square(0.0, 0.0, 100.0, 100.0))
        .values(|v| v.coverage_category = Value::Given(1))
}

fn sea(cell: &'static str, depth: f64) -> Thing {
    thing(cell, Class::DepthArea, square(0.0, 0.0, 100.0, 100.0)).depth(depth)
}

const AREA: Area = Area {
    south: 50.0,
    north: 50.1,
    west: 10.0,
    east: 10.1,
};

fn build(things: &[Thing]) -> Index {
    try_build(&AREA, things).unwrap()
}

fn try_build(area: &Area, things: &[Thing]) -> Result<Index, Refused> {
    let stored: Vec<Stored<'_>> = things
        .iter()
        .enumerate()
        .map(|(place, t)| Stored {
            cell: t.cell,
            place,
            class: t.class,
            record: &t.record,
            pieces: &t.pieces,
        })
        .collect();
    let mut names: Vec<&str> = things.iter().map(|t| t.cell).collect();
    names.sort_unstable();
    names.dedup();
    let cells: Vec<Header> = names
        .iter()
        .map(|&name| Header {
            name: name.to_owned(),
            agency: 1,
            edition: 1,
            update: 0,
            issued: (2026, 1, 1),
            behind: None,
            usage: ChartValue::Given(if name == "A" { 3 } else { 5 }),
            scale: ChartValue::Given(20_000),
            vertical_datum: ChartValue::Absent,
            sounding_datum: ChartValue::Given(12),
            signing: Default::default(),
        })
        .collect();
    Index::build(area, &stored, &cells)
}

/// The triangle that holds the place.
fn water_at(index: &Index, east: f64, north: f64) -> Water {
    let place = index.flat.xy(at(east, north));
    index
        .triangles()
        .iter()
        .find(|t| {
            let c = t.corners.map(|c| index.flat.xy(c));
            (0..3).all(|i| {
                let (a, b) = (c[i], c[(i + 1) % 3]);
                (b.x - a.x) * (place.y - a.y) - (b.y - a.y) * (place.x - a.x) >= -1e-6
            })
        })
        .map(|t| t.water)
        .unwrap()
}

#[test]
fn each_kind_of_hazard_gives_its_distance() {
    // Criterion 1: a thousandth of a degree is about 111 m north.
    let index = build(&[
        covered("B"),
        sea("B", 20.0),
        thing("B", Class::Land, square(40.0, 40.0, 42.0, 42.0)),
        thing("B", Class::UnsurveyedArea, square(60.0, 60.0, 62.0, 62.0)),
        thing("B", Class::Pile, Shape::Point(p(10.0, 20.0))),
        thing("B", Class::LateralBuoy, Shape::Point(p(10.0, 30.0))),
        thing("B", Class::Light, Shape::Point(p(20.0, 30.0))),
    ]);
    let north = |kind, east: f64, n: f64| index.distance(at(east, n), at(east, n), kind, 1_000.0);
    let near = |value: Option<f64>, metres: f64| {
        let value = value.unwrap();
        assert!(
            (value - metres).abs() < metres * 0.02 + 1.0,
            "{value} {metres}"
        );
    };
    near(north(Hazard::Land, 41.0, 39.0), 111.2);
    assert_eq!(north(Hazard::Land, 41.0, 41.0), Some(0.0));
    assert_eq!(
        index.distance(at(30.0, 41.0), at(50.0, 41.0), Hazard::Land, 10.0),
        Some(0.0)
    );
    near(north(Hazard::Unsurveyed, 61.0, 59.0), 111.2);
    near(north(Hazard::Structure, 10.0, 19.0), 111.2);
    near(north(Hazard::UnlitMark, 10.0, 29.0), 111.2);
    near(north(Hazard::LitMark, 20.0, 29.0), 111.2);
    let lit = at(20.0, 29.0);
    assert_eq!(index.distance(lit, lit, Hazard::UnlitMark, 500.0), None);
    assert_eq!(north(Hazard::Land, 80.0, 80.0), None);
}

#[test]
fn only_shoals_shallower_than_needed_count() {
    // Criterion 2.
    let shoal = |east: f64, depth: f64| {
        thing("B", Class::DepthArea, square(east, 40.0, east + 2.0, 42.0)).depth(depth)
    };
    let unknown = thing("B", Class::UnderwaterRock, Shape::Point(p(71.0, 41.0)));
    let index = build(&[
        covered("B"),
        sea("B", 20.0),
        shoal(20.0, 1.0),
        shoal(40.0, 3.0),
        unknown,
    ]);
    let at_shoal = |east: f64, required: f64| {
        let here = at(east, 41.0);
        index.distance(here, here, Hazard::Shallow { required }, 100.0)
    };
    assert_eq!(at_shoal(21.0, 2.5), Some(0.0));
    assert_eq!(at_shoal(41.0, 2.5), None);
    assert_eq!(at_shoal(41.0, 3.5), Some(0.0));
    assert_eq!(at_shoal(71.0, 0.5), Some(0.0));
    // SPEC-0203, criterion 7: the rock is a danger of its own; a shoal area is none.
    let at_danger = |east: f64, required: f64| {
        let here = at(east, 41.0);
        index.distance(here, here, Hazard::Danger { required }, 100.0)
    };
    assert_eq!(at_danger(71.0, 0.5), Some(0.0));
    assert_eq!(at_danger(21.0, 2.5), None);
}

#[test]
fn hazards_and_triangles_follow_the_deciding_cells() {
    // Criterion 4.
    let index = build(&[
        covered("A"),
        sea("A", 0.0),
        thing("A", Class::Land, square(30.0, 30.0, 40.0, 40.0)),
        thing("A", Class::Wreck, Shape::Point(p(70.0, 70.0))).depth(1.0),
        covered("B"),
        sea("B", 10.0),
    ]);
    let here = at(35.0, 35.0);
    assert_eq!(index.distance(here, here, Hazard::Land, 100.0), None);
    let required = Hazard::Shallow { required: 2.0 };
    assert_eq!(index.distance(here, here, required, 100.0), None);
    let wreck = at(70.0, 70.0);
    assert_eq!(index.distance(wreck, wreck, required, 100.0), Some(0.0));
    assert_eq!(water_at(&index, 35.0, 35.0), Water::Depth(10.0));
}

#[test]
fn a_place_on_the_edge_of_two_cells_has_the_zone_they_state() {
    // SPEC-0199, criterion 2: neither cell holds a place on the edge they share.
    let half = |cell, west: f64, east: f64, zone: u8| {
        [
            thing(cell, Class::Coverage, square(west, 0.0, east, 100.0))
                .values(|v| v.coverage_category = Value::Given(1)),
            thing(cell, Class::DataQuality, square(west, 0.0, east, 100.0))
                .values(|v| v.zone_of_confidence = Value::Given(zone)),
        ]
    };
    let things: Vec<Thing> = half("B", 0.0, 50.0, 1)
        .into_iter()
        .chain(half("C", 50.0, 100.0, 3))
        .collect();
    let index = build(&things);
    assert_eq!(index.zone(at(25.0, 50.0)), 1);
    assert_eq!(index.zone(at(50.0, 50.0)), 3);
    assert_eq!(index.zone(at(75.0, 50.0)), 3);
    assert_eq!(index.zone(at(100.0, 100.0)), 6);
}

#[test]
fn an_island_in_a_sea_and_the_edge_of_the_chart() {
    // Criterion 5.
    let coverage = thing("B", Class::Coverage, square(0.0, 0.0, 80.0, 100.0))
        .values(|v| v.coverage_category = Value::Given(1));
    let water = thing("B", Class::DepthArea, square(0.0, 0.0, 80.0, 100.0)).depth(12.0);
    let island = thing("B", Class::Land, square(40.0, 40.0, 60.0, 60.0));
    let index = build(&[coverage, water, island]);
    assert_eq!(water_at(&index, 50.0, 50.0), Water::Land);
    assert_eq!(water_at(&index, 20.0, 20.0), Water::Depth(12.0));
    assert_eq!(water_at(&index, 90.0, 50.0), Water::Uncovered);
    for (number, triangle) in index.triangles().iter().enumerate() {
        for (edge, neighbour) in triangle.neighbours.iter().enumerate() {
            let Some(other) = neighbour.map(|n| &index.triangles()[n as usize]) else {
                continue;
            };
            let (a, b) = (triangle.corners[edge], triangle.corners[(edge + 1) % 3]);
            assert!(other.corners.contains(&a) && other.corners.contains(&b));
            assert!(other.neighbours.contains(&u32::try_from(number).ok()));
        }
    }
}

#[test]
fn a_sounding_is_a_shoal() {
    // Criterion 2.
    let sounding = thing(
        "B",
        Class::Soundings,
        Shape::Soundings(vec![(p(50.0, 50.0), 0.5)]),
    );
    let index = build(&[covered("B"), sea("B", 20.0), sounding]);
    let here = at(50.0, 50.0);
    let required = |required| index.distance(here, here, Hazard::Shallow { required }, 100.0);
    assert_eq!(required(2.0), Some(0.0));
    assert_eq!(required(0.4), None);
}

#[test]
fn a_coarse_shoal_ends_where_the_finer_chart_starts_and_not_before() {
    // Criterion 4: the coarse cell says land everywhere, the harbour one has water in the
    // middle.
    let harbour = |west: f64, east: f64| {
        [
            thing("B", Class::Coverage, square(west, 20.0, east, 80.0))
                .values(|v| v.coverage_category = Value::Given(1)),
            thing("B", Class::DepthArea, square(west, 20.0, east, 80.0)).depth(10.0),
        ]
    };
    let mut things = vec![
        covered("A"),
        thing("A", Class::Land, square(0.0, 0.0, 100.0, 100.0)),
    ];
    things.extend(harbour(10.0, 40.0));
    things.extend(harbour(45.0, 80.0));
    let index = build(&things);
    // About 1 thousandth of a degree east inside the harbour cell: the coarse land is that near.
    let inside = at(11.0, 50.0);
    let found = index.distance(inside, inside, Hazard::Land, 500.0).unwrap();
    assert!((60.0..80.0).contains(&found), "{found}");
    // From one harbour cell to the other the coarse land lies between.
    assert_eq!(
        index.distance(at(30.0, 50.0), at(60.0, 50.0), Hazard::Land, 10.0),
        Some(0.0)
    );
}

#[test]
fn covered_water_of_no_charted_depth_is_a_shoal_of_unknown_depth() {
    // Criterion 2: the depth area covers only the western half.
    let half = thing("B", Class::DepthArea, square(0.0, 0.0, 50.0, 100.0)).depth(20.0);
    let index = build(&[covered("B"), half]);
    let required = Hazard::Shallow { required: 2.0 };
    let (west, east) = (at(25.0, 50.0), at(75.0, 50.0));
    assert_eq!(index.distance(west, west, required, 100.0), None);
    assert_eq!(index.distance(east, east, required, 100.0), Some(0.0));
    // From outside it, the distance is to where it begins, anywhere along that.
    let metres = geodesy::rhumb_line::inverse(at(45.0, 37.0), at(50.0, 37.0))
        .distance
        .metres();
    for north in [13.0, 37.0, 50.0, 71.0] {
        let beside = at(45.0, north);
        let found = index.distance(beside, beside, required, 1_000.0);
        assert!(
            found.is_some_and(|found| found <= metres && found > metres - 5.0),
            "{north}: {found:?} of {metres}"
        );
    }
}

#[test]
fn an_unlimited_reach_is_answered() {
    let index = build(&[thing("B", Class::Pile, Shape::Point(p(10.0, 20.0)))]);
    let here = at(10.0, 20.0);
    assert_eq!(
        index.distance(here, here, Hazard::Structure, f64::INFINITY),
        Some(0.0)
    );
}

#[test]
fn an_edge_that_reaches_round_the_world_is_taken_the_short_way() {
    // An edge from 169° W to 171° W, seen from a map whose west is 10° E.
    let point = |longitude: f64| Point {
        longitude: (longitude * 1e7) as i32,
        latitude: 500_500_000,
    };
    let line = Shape::Line(vec![point(-171.0), point(-169.0)]);
    let index = build(&[thing("B", Class::Coastline, line)]);
    let here = at(50.0, 50.0);
    assert_eq!(index.distance(here, here, Hazard::Land, 10_000.0), None);
}

#[test]
fn boundaries_that_cross_and_lie_on_each_other_are_meshed() {
    // Criterion 6.
    let index = build(&[
        covered("B"),
        sea("B", 10.0),
        sea("B", 10.0),
        thing("B", Class::Land, square(10.0, 10.0, 50.0, 50.0)),
        thing("B", Class::Land, square(30.0, 30.0, 70.0, 70.0)),
        thing("B", Class::Land, square(10.0, 10.0, 50.0, 10.0)),
    ]);
    assert!(!index.triangles().is_empty());
    assert_eq!(water_at(&index, 40.0, 40.0), Water::Land);
    assert_eq!(water_at(&index, 80.0, 80.0), Water::Depth(10.0));
}

#[test]
fn facing_lateral_marks_make_gates() {
    // Criterion 7: a thousandth of a degree east is about 72 m.
    let mark = |east: f64, north: f64, side: &str| {
        thing("B", Class::LateralBuoy, Shape::Point(p(east, north))).lateral(side)
    };
    let index = build(&[
        covered("B"),
        mark(10.0, 10.0, "1"),
        mark(12.0, 10.0, "2"),
        mark(10.0, 20.0, "3"),
        mark(12.0, 20.0, "4"),
        // Alone, and two of one side.
        mark(50.0, 50.0, "1"),
        mark(80.0, 80.0, "2"),
        mark(81.0, 80.0, "2"),
    ]);
    let gates = index.gates();
    assert_eq!(gates.len(), 2);
    assert_eq!(gates[0].port, at(10.0, 10.0));
    assert_eq!(gates[0].starboard, at(12.0, 10.0));
}

#[test]
fn portals_are_where_constrained_water_opens() {
    // Criterion 8: land along the west, open water 500 m east of it.
    let water = |west: f64, east: f64| {
        thing("B", Class::DepthArea, square(west, 0.0, east, 100.0)).depth(10.0)
    };
    let index = build(&[
        covered("B"),
        thing("B", Class::Land, square(0.0, 0.0, 10.0, 100.0)),
        water(10.0, 14.0),
        water(14.0, 30.0),
        water(30.0, 100.0),
    ]);
    assert!(!index.portals().is_empty());
    for portal in index.portals() {
        let middle = index.triangles()[portal.from].middle();
        assert!(
            index
                .distance(middle, middle, Hazard::Land, 500.0)
                .is_some()
        );
        let middle = index.triangles()[portal.to].middle();
        assert!(
            index
                .distance(middle, middle, Hazard::Land, 500.0)
                .is_none()
        );
    }
    let open = build(&[covered("B"), sea("B", 10.0)]);
    assert!(open.portals().is_empty());
}

#[test]
fn all_the_way_round_and_crowded_boundaries_are_refused() {
    // Criterion 9.
    let world = Area {
        south: 0.0,
        north: 1.0,
        west: -180.0,
        east: 180.0,
    };
    assert_eq!(try_build(&world, &[]).err(), Some(Refused::Area));
    // Each time round a little further on, so that no two of the boundaries are the same one.
    let ring = (0..30_000)
        .map(|i| {
            let further = f64::from(i / 77) * 2e-4;
            p(
                50.0 + f64::from(i % 7) * 0.1 + further,
                50.0 + f64::from(i % 11) * 0.1 + further,
            )
        })
        .collect();
    let crowd = thing("B", Class::Land, Shape::Area(vec![ring]));
    assert_eq!(try_build(&AREA, &[crowd]).err(), Some(Refused::TooMuch));
}

#[test]
fn too_wide_an_area_is_refused() {
    // Criterion 9.
    let wide = Area { east: 13.5, ..AREA };
    assert_eq!(try_build(&wide, &[]).err(), Some(Refused::Area));
    let not_one = Area {
        south: 51.0,
        ..AREA
    };
    assert_eq!(try_build(&not_one, &[]).err(), Some(Refused::Area));
    let line = Shape::Line(vec![p(1.0, 1.0); MAX_POSITIONS + 1]);
    let long = thing("B", Class::Coastline, line);
    assert_eq!(try_build(&AREA, &[long]).err(), Some(Refused::TooMuch));
}

proptest! {
    /// Criterion 3: never more than the geodesic distance, and close to it.
    #[test]
    fn a_distance_is_never_more_than_the_true_one(
        latitude in -60.0..59.5_f64,
        longitude in -180.0..180.0_f64,
        leg in (0.0..0.5_f64, 0.0..0.5_f64),
        rock in (0.0..0.5_f64, 0.0..0.5_f64),
    ) {
        let wrap = |degrees: f64| degrees - 360.0 * (degrees / 360.0).round();
        let area = Area {
            south: latitude,
            north: latitude + 0.5,
            west: wrap(longitude),
            east: wrap(longitude + 0.5),
        };
        let place = |(north, east): (f64, f64)| {
            Position::from_degrees(latitude + north, wrap(longitude + east)).unwrap()
        };
        let (from, hazard) = (place(leg), place(rock));
        let point = Point {
            longitude: (hazard.longitude_degrees() * 1e7).round() as i32,
            latitude: (hazard.latitude_degrees() * 1e7).round() as i32,
        };
        let rock = thing("B", Class::UnderwaterRock, Shape::Point(point)).depth(1.0);
        let index = try_build(&area, &[rock]).unwrap();
        let found = index
            .distance(from, from, Hazard::Shallow { required: 2.0 }, 200_000.0)
            .unwrap();
        let exact = geodesic::inverse(from, hazard).distance.metres();
        prop_assert!(found <= exact + 0.05, "{found} {exact}");
        prop_assert!(found >= exact * 0.97 - 0.05, "{found} {exact}");
    }

    /// Criteria 4 and 5: the banded edges of a ring hold the places that the ring holds.
    #[test]
    fn a_ring_holds_what_all_its_edges_say(
        corners in prop::collection::vec((0.0..0.1_f64, 0.0..0.1_f64), 3..80),
        east in 0.0..0.1_f64,
        north in 0.0..0.1_f64,
    ) {
        let flat = super::flat::Flat::over(&AREA).unwrap();
        let ring: Vec<Point> = corners.iter().map(|&(x, y)| p(x, y)).collect();
        let edges = flat.line(&ring);
        let at = flat.stored(p(east, north));
        let crossings = edges
            .iter()
            .zip(edges.iter().cycle().skip(1))
            .filter(|&(a, b)| {
                (a.y > at.y) != (b.y > at.y)
                    && at.x < a.x + (at.y - a.y) / (b.y - a.y) * (b.x - a.x)
            })
            .count();
        let banded = super::hazards::Ring::new(&flat, std::slice::from_ref(&ring));
        prop_assert_eq!(banded.holds(at), crossings % 2 == 1);
    }
}

#[test]
fn the_worst_zone_around_a_corner_of_four_cells_is_the_places() {
    // SPEC-0199, criterion 2.
    let quarters = [(0.0, 0.0), (50.0, 0.0), (0.0, 50.0), (50.0, 50.0)];
    for poor in 0..quarters.len() {
        let things: Vec<Thing> = ["B", "C", "D", "E"]
            .into_iter()
            .zip(quarters)
            .enumerate()
            .flat_map(|(number, (cell, (west, south)))| {
                let part = square(west, south, west + 50.0, south + 50.0);
                let zone = if number == poor { 3 } else { 1 };
                [
                    thing(cell, Class::Coverage, part.clone())
                        .values(|v| v.coverage_category = Value::Given(1)),
                    thing(cell, Class::DataQuality, part)
                        .values(|v| v.zone_of_confidence = Value::Given(zone)),
                ]
            })
            .collect();
        assert_eq!(build(&things).zone(at(50.0, 50.0)), 3, "{poor}");
    }
}

// SPEC-0203, criterion 15: a place to go round a thing needs a place of the mesh near it.
#[test]
fn rocks_and_structures_give_the_mesh_places() {
    let rock = thing("B", Class::UnderwaterRock, Shape::Point(p(50.0, 50.0)));
    let pontoon = thing("B", Class::Pontoon, square(20.0, 20.0, 21.0, 20.2));
    let pier = thing(
        "B",
        Class::ShorelineConstruction,
        Shape::Line(vec![p(70.0, 70.0), p(70.0, 71.0)]),
    );
    let index = build(&[covered("B"), sea("B", 10.0), rock, pontoon, pier]);
    let corner = |east, north| {
        let place = index.flat.xy(at(east, north));
        index.triangles().iter().any(|triangle| {
            triangle.corners.iter().any(|&corner| {
                let corner = index.flat.xy(corner);
                (corner.x - place.x).hypot(corner.y - place.y) < 0.1
            })
        })
    };
    for (east, north) in [(50.0, 50.0), (20.0, 20.0), (21.0, 20.2), (70.0, 71.0)] {
        assert!(corner(east, north), "{east} {north}");
    }
    // A line or a point of what says where water is gives none, nor does a thing outside.
    let islet = thing("B", Class::Land, Shape::Point(p(30.0, 80.0)));
    let contour = thing(
        "B",
        Class::DepthArea,
        Shape::Line(vec![p(40.0, 80.0), p(40.0, 81.0)]),
    );
    let outside = thing("B", Class::UnderwaterRock, Shape::Point(p(130.0, 50.0)));
    let without = build(&[covered("B"), sea("B", 10.0)]);
    let with = build(&[covered("B"), sea("B", 10.0), islet, contour, outside]);
    assert_eq!(with.triangles().len(), without.triangles().len());
    // What is at a triangle is still what the areas say.
    for triangle in index.triangles() {
        assert!(matches!(triangle.water, Water::Depth(_) | Water::Uncovered));
    }
}

/// The S-101 name of what the S-57 number of the attribute means.
fn s101(number: u16) -> Code {
    Code::Name(
        match number {
            36 => "categoryOfLateralMark",
            _ => panic!("{number}"),
        }
        .into(),
    )
}

#[test]
fn a_danger_is_poorly_surveyed_by_the_zones_of_its_own_cell_where_it_lies() {
    let rock =
        |east: f64| thing("A", Class::UnderwaterRock, Shape::Point(p(east, 41.0))).depth(1.0);
    let quality = |cell, west: f64, zone: Option<u8>| {
        thing(
            cell,
            Class::DataQuality,
            square(west, 0.0, west + 20.0, 80.0),
        )
        .values(|v| {
            v.zone_of_confidence = zone.map_or(Value::Unknown, Value::Given);
        })
    };
    let index = build(&[
        covered("A"),
        sea("A", 20.0),
        covered("B"),
        rock(10.0),
        quality("A", 0.0, Some(3)),
        rock(30.0),
        quality("A", 20.0, Some(4)),
        rock(50.0),
        quality("A", 40.0, None),
        // No area of its own cell holds this one, though another cell's does.
        rock(70.0),
        quality("B", 60.0, Some(1)),
    ]);
    for (east, poor) in [(10.0, false), (30.0, true), (50.0, true), (70.0, true)] {
        let here = at(east, 41.0);
        let found = index.distance(here, here, Hazard::PoorDanger { required: 2.0 }, 1.0);
        assert_eq!(found.is_some(), poor, "{east}");
        let danger = index.distance(here, here, Hazard::Danger { required: 2.0 }, 1.0);
        assert_eq!(danger, Some(0.0), "{east}");
    }
    // A rock just as deep as is needed is no danger.
    let here = at(30.0, 41.0);
    let just = index.distance(here, here, Hazard::PoorDanger { required: 1.0 }, 1.0);
    assert_eq!(just, None);
}
