//! SPEC-0299: the measures by which cells are ordered and found enlarged.

use engine_api::Area;

use super::{enlarged, finest_in, great_jump, inside, rank};
use crate::model::{Class, Code, FeatureId, Quality, Value, Values};
use crate::pieces::{Piece, Point, Shape, Topology};
use crate::portray::Sheet;
use crate::portray::picture::Frame;
use crate::query::Stored;
use crate::record::Record;
use geodesy::Position;

/// West, east, south and north, in degrees.
type Bounds = (f64, f64, f64, f64);

/// A picture of four degrees by one, 100 pixels a degree.
fn frame() -> Frame {
    let area = Area {
        south: 0.0,
        north: 1.0,
        west: 0.0,
        east: 4.0,
    };
    Frame::new(&[], Some(&area), 400).unwrap()
}

fn coverage((west, east, south, north): Bounds) -> (Record, [Piece; 1]) {
    let ring = [(west, south), (east, south), (east, north), (west, north)]
        .map(|(lon, lat)| Point::new(Position::from_degrees(lat, lon).unwrap()));
    let record = Record {
        id: FeatureId {
            agency: 1,
            number: 1,
            subdivision: 1,
        },
        source: Code::Number(0),
        name: "DataCoverage".into(),
        values: Values {
            coverage_category: Value::Given(1),
            ..Values::default()
        },
        attributes: Vec::new(),
        written: Vec::new(),
        links: Vec::new(),
        qualities: Vec::new(),
    };
    let piece = Piece {
        shape: Shape::Area(vec![ring.to_vec()]),
        quality: Quality::default(),
    };
    (record, [piece])
}

/// Calls with one sheet for each cell: its scale and what it covers.
fn with_sheets<T>(cells: &[(Option<u32>, Bounds)], call: impl FnOnce(&[Sheet<'_>]) -> T) -> T {
    let made: Vec<_> = cells.iter().map(|&(_, bounds)| coverage(bounds)).collect();
    let stored: Vec<_> = made
        .iter()
        .map(|(record, pieces)| {
            [Stored {
                cell: "TEST",
                place: 0,
                class: Class::Coverage,
                record,
                pieces,
            }]
        })
        .collect();
    let topology = Topology::default();
    let sheets: Vec<_> = cells
        .iter()
        .zip(&stored)
        .map(|(&(scale, _), features)| Sheet {
            cell: "TEST",
            scale,
            features,
            topology: &topology,
        })
        .collect();
    call(&sheets)
}

/// SPEC-0299, criteria 4 and 5.
#[test]
fn a_cell_suits_from_four_times_reduced_to_twice_enlarged() {
    let tier = |display| rank(Some(100_000), display).0;
    assert_eq!(tier(400_000.0), 2);
    assert_eq!(tier(400_001.0), 1);
    assert_eq!(tier(50_000.0), 2);
    assert_eq!(tier(49_999.0), 1);
    assert_eq!(rank(None, 50_000.0).0, 0);
    assert_eq!(rank(Some(0), 50_000.0).0, 0);
}

/// SPEC-0299, criterion 2.
#[test]
fn the_finest_cell_is_of_those_that_cover_something_of_the_picture() {
    let finest = |bounds| {
        with_sheets(&[(Some(9_000), bounds)], |sheets| {
            finest_in(&frame(), sheets)
        })
    };
    assert_eq!(finest((1.0, 2.0, 0.2, 0.8)), Some(9_000));
    // Beside it, above it or below it, also where they only touch.
    assert_eq!(finest((4.0, 5.0, 0.2, 0.8)), None);
    assert_eq!(finest((-1.0, 0.0, 0.2, 0.8)), None);
    assert_eq!(finest((1.0, 2.0, 1.0, 2.0)), None);
    assert_eq!(finest((1.0, 2.0, -2.0, -1.0)), None);
    assert_eq!(finest((5.0, 6.0, 0.2, 0.8)), None);
}

/// SPEC-0299, criterion 6.
#[test]
fn a_great_jump_is_more_than_three_steps_between_cells_that_meet() {
    let jump = |under: u32, over: u32, other: Bounds| {
        let cells = [(Some(under), (1.0, 2.0, 0.3, 0.6)), (Some(over), other)];
        with_sheets(&cells, |sheets| {
            great_jump(&frame(), &sheets[0], &sheets[1])
        })
    };
    let within = (1.2, 1.8, 0.4, 0.5);
    assert!(jump(10_000_000, 600_000, within));
    assert!(!jump(10_000_000, 700_000, within));
    assert!(!jump(12_000_000, 700_000, within));
    assert!(!jump(600_000, 10_000_000, within));
    // Apart or only touching, on each side.
    for apart in [
        (2.0, 3.0, 0.4, 0.5),
        (0.0, 1.0, 0.4, 0.5),
        (1.2, 1.8, 0.6, 0.8),
        (1.2, 1.8, 0.1, 0.3),
        (3.0, 3.5, 0.4, 0.5),
        (1.2, 1.8, 0.8, 0.9),
    ] {
        assert!(!jump(10_000_000, 600_000, apart), "{apart:?}");
    }
}

/// SPEC-0299, criterion 1.
#[test]
fn a_point_is_inside_an_odd_number_of_rings() {
    let triangle = vec![vec![(10.0, 10.0), (20.0, 10.0), (10.0, 20.0)]];
    assert!(inside(&triangle, (12.0, 12.0)));
    assert!(inside(&triangle, (17.0, 12.0)));
    assert!(!inside(&triangle, (19.0, 12.0)));
    assert!(!inside(&triangle, (18.0, 18.0)));
    assert!(!inside(&triangle, (5.0, 12.0)));
    let square = |low: f64, high: f64| vec![(low, low), (high, low), (high, high), (low, high)];
    let one = vec![square(10.0, 20.0)];
    // Of the edges, the one to the left and above belong to it.
    assert!(inside(&one, (10.0, 15.0)));
    assert!(!inside(&one, (20.0, 15.0)));
    assert!(inside(&one, (15.0, 10.0)));
    assert!(!inside(&one, (15.0, 20.0)));
    let holed = vec![square(10.0, 40.0), square(20.0, 30.0)];
    assert!(inside(&holed, (15.0, 25.0)));
    assert!(!inside(&holed, (25.0, 25.0)));
}

/// SPEC-0299, criterion 1.
#[test]
fn the_enlargement_is_of_the_cell_at_the_middle_of_the_picture() {
    let about_the_middle = (1.9, 2.1, 0.4, 0.6);
    let factor = with_sheets(&[(Some(8_414_000), about_the_middle)], |sheets| {
        enlarged(&frame(), sheets)
    })
    .unwrap();
    assert!((factor - 2.0).abs() < 0.01, "{factor}");
}
