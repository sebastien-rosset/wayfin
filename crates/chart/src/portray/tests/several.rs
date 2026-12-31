//! SPEC-0276, criteria 1 and 2: cells over one another.

use engine_api::{ChartPicture, Palette};

use super::{Made, colour_at, colours, depth_area, land, made, request, square};
use crate::model::{Class, Value, Values};
use crate::pieces::Topology;
use crate::portray::{Sheet, draw_cells};
use crate::query::Stored;

/// The coverage of a cell: a square from `west` one degree wide.
fn coverage(west: f64) -> Made {
    let values = Values {
        coverage_category: Value::Given(1),
        ..Values::default()
    };
    made(
        Class::Coverage,
        "DataCoverage",
        square(west, west + 1.0),
        values,
    )
}

fn stored<'a>(cell: &'a str, features: &'a [Made]) -> Vec<Stored<'a>> {
    features
        .iter()
        .enumerate()
        .map(|(place, one)| Stored {
            cell,
            place,
            class: one.class,
            record: &one.record,
            pieces: &one.pieces,
        })
        .collect()
}

/// A coarse cell of land over two squares, and a fine one that covers the western square with
/// deep water.
fn picture(coarse_first: bool) -> ChartPicture {
    let coarse_features = [land(0.0), land(1.0)];
    let fine_features = [coverage(0.0), depth_area(0.0, 30.0, 40.0)];
    let topology = Topology::default();
    let coarse_stored = stored("COARSE", &coarse_features);
    let fine_stored = stored("FINE", &fine_features);
    let coarse = Sheet {
        cell: "COARSE",
        scale: Some(80_000),
        features: &coarse_stored,
        topology: &topology,
    };
    let fine = Sheet {
        cell: "FINE",
        scale: Some(12_000),
        features: &fine_stored,
        topology: &topology,
    };
    let sheets = if coarse_first {
        [coarse, fine]
    } else {
        [fine, coarse]
    };
    let mut request = request();
    request.area = None;
    draw_cells(&sheets, &request).unwrap()
}

/// SPEC-0276, criteria 1 and 2.
#[test]
fn the_more_detailed_cell_is_seen_where_it_covers() {
    let day = colours(Palette::Day);
    for coarse_first in [true, false] {
        let picture = picture(coarse_first);
        // The box of both cells: two squares of 200 pixels.
        assert_eq!(picture.width, 400);
        assert_eq!(colour_at(&picture, 0), day.0["DEPDW"], "{coarse_first}");
        assert_eq!(colour_at(&picture, 2), day.0["LANDA"], "{coarse_first}");
        assert_eq!(picture.features_drawn, 3);
    }
}
