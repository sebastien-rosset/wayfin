//! SPEC-0233, criteria 3 to 5: the coarse grid, in metres east and north of 50° N 10° E.

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use engine_api::ChartValue;

use super::*;
use crate::model::{Code, FeatureId};
use crate::pieces::Piece;
use crate::plane::{Plane, Xy};
use crate::record::Record;
use engine_api::ChartValues;

fn origin() -> Position {
    Position::from_degrees(50.0, 10.0).unwrap()
}

fn at(x: f64, y: f64) -> Position {
    let (longitude, latitude) = Plane::at(origin()).point(Xy { x, y }).degrees();
    Position::from_degrees(latitude, longitude).unwrap()
}

fn ring(corners: &[(f64, f64)]) -> Vec<Point> {
    corners.iter().map(|&(x, y)| Point::new(at(x, y))).collect()
}

fn square(west: f64, south: f64, east: f64, north: f64) -> Vec<Point> {
    ring(&[(west, south), (east, south), (east, north), (west, north)])
}

struct Thing {
    class: Class,
    record: Record,
    pieces: [Piece; 1],
}

fn thing(class: Class, rings: Vec<Vec<Point>>, values: ChartValues) -> Thing {
    Thing {
        class,
        record: Record {
            id: FeatureId {
                agency: 1,
                number: 1,
                subdivision: 0,
            },
            source: Code::Number(1),
            name: "".into(),
            values,
            attributes: Vec::new(),
            written: Vec::new(),
            links: Vec::new(),
            qualities: Vec::new(),
        },
        pieces: [Piece {
            shape: Shape::Area(rings),
            quality: Default::default(),
        }],
    }
}

fn coverage(rings: Vec<Point>) -> Thing {
    let values = ChartValues {
        coverage_category: ChartValue::Given(1),
        ..Default::default()
    };
    thing(Class::Coverage, vec![rings], values)
}

fn water(rings: Vec<Vec<Point>>, depth: f64) -> Thing {
    let values = ChartValues {
        depth_from: ChartValue::Given(depth),
        ..Default::default()
    };
    thing(Class::DepthArea, rings, values)
}

/// A grid of 100 m squares over 2 km each way from the origin, with the things added.
fn grid(things: &[Thing]) -> Coarse {
    let corner = at(2_000.0, 2_000.0);
    let area = Area {
        south: 50.0,
        west: 10.0,
        north: corner.latitude_degrees(),
        east: corner.longitude_degrees(),
    };
    let mut grid = Coarse::new(&area, 100.0).unwrap();
    add(&mut grid, "C", things);
    grid
}

fn add(grid: &mut Coarse, cell: &str, things: &[Thing]) {
    let stored: Vec<Stored<'_>> = things
        .iter()
        .enumerate()
        .map(|(place, thing)| Stored {
            cell,
            place,
            class: thing.class,
            record: &thing.record,
            pieces: &thing.pieces,
        })
        .collect();
    grid.add(&stored, &[], 2.5);
}

fn open(grid: &Coarse, x: f64, y: f64) -> bool {
    let (column, row) = grid.holding(at(x, y));
    grid.square(column, row).is_some_and(|s| grid.is_open(s))
}

fn all() -> Vec<Point> {
    square(-100.0, -100.0, 2_200.0, 2_200.0)
}

#[test]
fn a_square_is_open_where_any_of_it_is_deep_enough() {
    // A strip 10 m wide, and an area with a hole.
    let strip = square(505.0, 0.0, 515.0, 2_000.0);
    let holed = water(
        vec![
            square(1_000.0, 1_000.0, 1_800.0, 1_800.0),
            square(1_200.0, 1_200.0, 1_600.0, 1_600.0),
        ],
        2.5,
    );
    let grid = grid(&[coverage(all()), water(vec![strip], 10.0), holed]);
    assert!(open(&grid, 550.0, 50.0));
    assert!(open(&grid, 550.0, 1_950.0));
    assert!(!open(&grid, 650.0, 50.0));
    assert!(!open(&grid, 450.0, 50.0));
    assert!(open(&grid, 1_100.0, 1_450.0));
    assert!(!open(&grid, 1_400.0, 1_400.0));
}

#[test]
fn water_too_shallow_or_on_no_chart_is_closed() {
    let shallow = water(vec![square(0.0, 0.0, 900.0, 900.0)], 2.4);
    let uncharted = water(vec![square(1_000.0, 1_000.0, 1_900.0, 1_900.0)], 10.0);
    let grid = grid(&[coverage(square(0.0, 0.0, 950.0, 950.0)), shallow, uncharted]);
    assert!(!open(&grid, 450.0, 450.0));
    assert!(!open(&grid, 1_450.0, 1_450.0));
}

#[test]
fn the_most_detailed_charts_of_a_square_decide() {
    // A small-scale cell says deep where a harbour cell covers and charts nothing deep.
    let header = |name: &str, usage| Header {
        name: name.to_owned(),
        agency: 550,
        edition: 1,
        update: 0,
        issued: (2026, 1, 1),
        behind: None,
        usage: ChartValue::Given(usage),
        scale: ChartValue::Absent,
        vertical_datum: ChartValue::Absent,
        sounding_datum: ChartValue::Absent,
        signing: Default::default(),
    };
    let cells = [header("A", 2), header("H", 5)];
    let coarse_water = [coverage(all()), water(vec![all()], 10.0)];
    let harbour = [coverage(square(0.0, 0.0, 900.0, 900.0))];
    let mut grid = grid(&[]);
    for (cell, things) in [("A", &coarse_water[..]), ("H", &harbour[..])] {
        let stored: Vec<Stored<'_>> = things
            .iter()
            .enumerate()
            .map(|(place, thing)| Stored {
                cell,
                place,
                class: thing.class,
                record: &thing.record,
                pieces: &thing.pieces,
            })
            .collect();
        grid.add(&stored, &cells, 2.5);
    }
    assert!(!open(&grid, 450.0, 450.0));
    assert!(open(&grid, 1_450.0, 1_450.0));
}

/// Water but for a wall from the south to 1500 m north, between x 900 and 1100.
fn walled() -> Coarse {
    grid(&[
        coverage(all()),
        water(vec![square(0.0, 0.0, 850.0, 2_000.0)], 10.0),
        water(vec![square(1_150.0, 0.0, 2_000.0, 2_000.0)], 10.0),
        water(vec![square(850.0, 1_550.0, 1_150.0, 2_000.0)], 10.0),
    ])
}

#[test]
fn a_way_goes_round_what_is_closed() {
    let grid = walled();
    let way = grid.way(at(200.0, 200.0), at(1_800.0, 200.0)).unwrap();
    let plane = Plane::at(origin());
    let north = way
        .iter()
        .map(|&p| plane.xy(Point::new(p)).y)
        .fold(f64::MIN, f64::max);
    assert!(north > 1_550.0, "{north}");
    // From square to neighbouring square.
    for pair in way.windows(2) {
        let (a, b) = (plane.xy(Point::new(pair[0])), plane.xy(Point::new(pair[1])));
        assert!((a.x - b.x).hypot(a.y - b.y) < 150.0);
    }
}

#[test]
fn a_way_that_is_closed_is_none() {
    let mut grid = walled();
    grid.close(at(1_000.0, 1_750.0), 3);
    assert!(!open(&grid, 1_000.0, 1_750.0));
    assert_eq!(grid.way(at(200.0, 200.0), at(1_800.0, 200.0)), None);
}

#[test]
fn an_end_beside_open_water_is_taken_to_it() {
    let grid = walled();
    // In the wall, a few squares from water; and far from any.
    assert!(grid.way(at(950.0, 200.0), at(200.0, 200.0)).is_some());
    assert_eq!(grid.way(at(200.0, 4_000.0), at(200.0, 200.0)), None);
}

#[test]
fn room_counts_the_open_squares_about_a_place() {
    let grid = walled();
    assert_eq!(grid.room(at(450.0, 450.0)), 25);
    // Two of the five columns about the middle of the wall are all wall.
    assert_eq!(grid.room(at(1_000.0, 450.0)), 15);
}

#[test]
fn a_grid_of_no_area_or_too_many_squares_is_none() {
    let area = |north, east| Area {
        south: 50.0,
        west: 10.0,
        north,
        east,
    };
    assert!(Coarse::new(&area(50.0, 11.0), 100.0).is_none());
    assert!(Coarse::new(&area(53.0, 13.0), 10.0).is_none());
}

/// A grid of 0.01° squares, ten east and ten north, from 50° N 179.95° E.
fn across_the_date_line() -> Coarse {
    let area = Area {
        south: 50.0,
        west: 179.95,
        north: 50.099_999,
        east: -179.95,
    };
    let mut grid = Coarse::new(&area, 1_111.2).unwrap();
    grid.east_step = 0.01;
    grid
}

#[test]
fn a_square_is_found_and_placed_across_the_date_line() {
    let grid = across_the_date_line();
    assert_eq!((grid.columns >= 7, grid.rows), (true, 10));
    let place = Position::from_degrees(50.025, -179.985).unwrap();
    assert_eq!(grid.holding(place), (6, 2));
    let square = grid.square(6, 2).unwrap();
    assert_eq!(square, 2 * grid.columns + 6);
    let middle = grid.middle(square).unwrap();
    assert!((middle.latitude_degrees() - 50.025).abs() < 1e-9);
    assert!((middle.longitude_degrees() + 179.985).abs() < 1e-9);
    assert_eq!(grid.square(grid.columns as isize, 0), None);
    assert_eq!(grid.square(0, 10), None);
    assert_eq!(grid.square(-1, 0), None);
}

/// The squares that the rings touch, as columns and rows, of a grid with squares of one unit.
fn touched(corners: &[(f64, f64)]) -> Vec<(usize, usize)> {
    let mut grid = across_the_date_line();
    (grid.west, grid.south) = (10.0, 50.0);
    (grid.columns, grid.rows) = (10, 10);
    let ring = corners
        .iter()
        .map(|&(x, y)| {
            Point::new(Position::from_degrees(50.0 + y * 0.01, 10.0 + x * grid.east_step).unwrap())
        })
        .collect();
    let mut grid_step = grid.clone();
    grid_step.north_step = 0.01;
    let mut found: Vec<(usize, usize)> = grid_step
        .drawn(&[ring])
        .into_iter()
        .map(|square| (square % 10, square / 10))
        .collect();
    found.sort_unstable();
    found.dedup();
    found
}

#[test]
fn an_area_touches_the_squares_that_it_holds_and_that_its_edges_cross() {
    let all = |columns: std::ops::Range<usize>, rows: std::ops::Range<usize>| {
        let mut squares: Vec<(usize, usize)> = columns
            .flat_map(|column| rows.clone().map(move |row| (column, row)))
            .collect();
        squares.sort_unstable();
        squares
    };
    // A square of the grid and a half each way, from the middle of one.
    assert_eq!(
        touched(&[(2.5, 3.5), (5.5, 3.5), (5.5, 6.5), (2.5, 6.5)]),
        all(2..6, 3..7)
    );
    // A thin sliver holds no middle and is drawn by its edges.
    assert_eq!(
        touched(&[(1.2, 2.1), (7.8, 2.1), (7.8, 2.2), (1.2, 2.2)]),
        all(1..8, 2..3)
    );
    // A triangle leaves the far corner.
    let triangle = touched(&[(0.1, 0.1), (8.9, 0.1), (0.1, 8.9)]);
    assert!(triangle.contains(&(3, 3)) && triangle.contains(&(8, 0)));
    assert!(!triangle.contains(&(6, 6)) && !triangle.contains(&(8, 8)));
    // Beyond the grid there is nothing.
    assert_eq!(
        touched(&[(8.5, 8.5), (30.0, 8.5), (30.0, 30.0), (8.5, 30.0)]),
        all(8..10, 8..10)
    );
}

#[test]
fn a_coverage_that_says_there_is_no_data_covers_nothing() {
    let mut none = coverage(all());
    none.record.values.coverage_category = ChartValue::Given(2);
    let grid = grid(&[none, water(vec![all()], 10.0)]);
    assert!(!open(&grid, 450.0, 450.0));
}

#[test]
fn an_end_is_taken_to_the_nearest_open_square() {
    let grid = grid(&[
        coverage(all()),
        water(vec![square(1_010.0, 1_010.0, 1_090.0, 1_090.0)], 10.0),
        water(vec![square(1_510.0, 1_010.0, 1_590.0, 1_090.0)], 10.0),
    ]);
    let way = grid
        .way(at(1_250.0, 1_050.0), at(1_150.0, 1_050.0))
        .unwrap();
    assert_eq!(way.len(), 1);
    assert!(Plane::at(origin()).xy(Point::new(way[0])).x < 1_100.0);
    // Ten squares off is within reach and eleven is not.
    assert!(
        grid.way(at(1_050.0, 2_050.0), at(1_050.0, 1_050.0))
            .is_some()
    );
    assert!(
        grid.way(at(1_050.0, 2_250.0), at(1_050.0, 1_050.0))
            .is_none()
    );
}

#[test]
fn a_way_keeps_a_square_off_what_is_closed_where_that_costs_little() {
    let grid = grid(&[
        coverage(all()),
        water(vec![square(10.0, 510.0, 1_990.0, 1_490.0)], 10.0),
    ]);
    let way = grid.way(at(50.0, 550.0), at(1_950.0, 550.0)).unwrap();
    let plane = Plane::at(origin());
    let middle = way
        .iter()
        .map(|&p| plane.xy(Point::new(p)))
        .filter(|p| (600.0..1_400.0).contains(&p.x));
    for place in middle {
        assert!(place.y > 600.0, "{}", place.y);
    }
    // And it goes no farther round than it must.
    assert!(way.len() <= 22, "{}", way.len());
}

#[test]
fn closing_takes_the_squares_about_a_place_and_no_more() {
    let mut grid = grid(&[coverage(all()), water(vec![all()], 10.0)]);
    grid.close(at(1_050.0, 1_050.0), 1);
    for (x, y) in [(950.0, 950.0), (1_150.0, 1_150.0), (1_050.0, 1_050.0)] {
        assert!(!open(&grid, x, y));
    }
    for (x, y) in [(850.0, 1_050.0), (1_250.0, 1_050.0), (1_050.0, 1_250.0)] {
        assert!(open(&grid, x, y));
    }
    assert_eq!(grid.room(at(1_050.0, 1_050.0)), 16);
}

/// SPEC-0233, criterion 10: the squares are no smaller than lets the grid of a wide area be made.
#[test]
fn the_finest_squares_of_an_area_make_a_grid() {
    for (south, high, wide) in [(0.0, 10.0, 10.0), (45.0, 3.3, 9.0), (60.0, 0.5, 0.5)] {
        let area = Area {
            south,
            north: south + high,
            west: 175.0,
            east: if 175.0 + wide > 180.0 {
                wide - 185.0
            } else {
                175.0 + wide
            },
        };
        let finest = Coarse::finest(&area);
        assert!(Coarse::new(&area, finest).is_some(), "{area:?} {finest}");
        assert!(
            Coarse::new(&area, finest * 0.9).is_none(),
            "{area:?} {finest}"
        );
    }
}
