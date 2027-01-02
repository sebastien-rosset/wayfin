//! SPEC-0323, criterion 1: a cell portrayed by the catalogue.

use std::path::Path;

use engine_api::{ChartLayer, DisplayCategory, utc_millis};

use super::*;
use crate::model::{Attribute, Class, Code, FeatureId, Quality, Value, Values};
use crate::pieces::{EdgeRef, Piece, Point, Shape, Topology};
use crate::query::Stored;
use crate::record::Record;

fn point(longitude: f64, latitude: f64) -> Point {
    Point {
        longitude: (longitude * 1e7) as i32,
        latitude: (latitude * 1e7) as i32,
    }
}

fn square() -> Shape {
    let corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
    Shape::Area(vec![corners.map(|(x, y)| point(x, y)).to_vec()])
}

fn record(name: &str, values: Values, attributes: &[(&str, &str)]) -> Record {
    Record {
        id: FeatureId {
            agency: 1,
            number: 1,
            subdivision: 1,
        },
        source: Code::Number(0),
        name: name.into(),
        values,
        attributes: attributes
            .iter()
            .map(|&(name, text)| Attribute {
                code: Code::Name(name.into()),
                text: text.to_owned(),
                national: false,
            })
            .collect(),
        written: Vec::new(),
        links: Vec::new(),
        qualities: Vec::new(),
    }
}

/// A depth area, a coastline, a zone that lets the water through, two buoys that are there in
/// March only, and soundings.
fn mesh(change: impl FnOnce(&mut ChartPictureRequest)) -> ChartMesh {
    let march = [
        ("fixedDateRange.dateStart", "20270301"),
        ("fixedDateRange.dateEnd", "20270331"),
    ];
    let depths = Values {
        depth_from: Value::Given(5.0),
        depth_to: Value::Given(10.0),
        ..Values::default()
    };
    let buoy = "SpecialPurposeGeneralBuoy";
    let there = Shape::Point(point(0.5, 0.5));
    let made = [
        (Class::DepthArea, record("DepthArea", depths, &[]), square()),
        (
            Class::Coastline,
            record("Coastline", Values::default(), &[]),
            Shape::Line(vec![point(0.0, 0.5), point(1.0, 0.5)]),
        ),
        (
            Class::Other,
            record("SeparationZoneOrLine", Values::default(), &[]),
            square(),
        ),
        (
            Class::Other,
            record(buoy, Values::default(), &march),
            there.clone(),
        ),
        (Class::Other, record(buoy, Values::default(), &march), there),
        (
            Class::Soundings,
            record("Sounding", Values::default(), &[]),
            Shape::Soundings(vec![(point(0.5, 0.5), 7.0)]),
        ),
    ];
    let pieces: Vec<[Piece; 1]> = made
        .iter()
        .map(|one| {
            [Piece {
                shape: one.2.clone(),
                quality: Quality::default(),
            }]
        })
        .collect();
    let features: Vec<Stored<'_>> = made
        .iter()
        .zip(&pieces)
        .enumerate()
        .map(|(place, (one, pieces))| Stored {
            cell: "TEST",
            place,
            class: one.0,
            record: &one.1,
            pieces,
        })
        .collect();
    // The coastline runs along an edge that is drawn, one that is masked and one that is the
    // limit of the data.
    let used = |edge, masked, data_limit| EdgeRef {
        edge,
        reversed: false,
        masked,
        data_limit,
    };
    let mut topology = Topology::default();
    let run = vec![
        used(7, false, false),
        used(8, true, false),
        used(9, false, true),
    ];
    topology.features.insert(1, vec![run]);
    let line = |edge| Line {
        edge,
        along: 0.0,
        places: vec![[0, edge as i16], [100, edge as i16]],
    };
    let tile = Tile {
        areas: vec![area(0), area(2)],
        lines: vec![line(7), line(8), line(9)],
        marks: Vec::new(),
    };
    let address = Address {
        zoom: 8,
        x: 128,
        y: 127,
    };
    let catalogue = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../third-party-data/iho/s101-portrayal-catalogue-2.0.0");
    let mut request = ChartPictureRequest::new("TEST", catalogue);
    change(&mut request);
    let sheet = Sheet {
        cell: "TEST",
        scale: None,
        features: &features,
        topology: &topology,
    };
    let at = utc_millis("2027-05-01T12:00:00Z");
    mesh_cell(&sheet, &[(address, tile)].into(), &request, at).unwrap()
}

fn left_out(mesh: &ChartMesh, name: &str) -> usize {
    mesh.left_out.get(name).copied().unwrap_or(0)
}

/// SPEC-0323, criterion 1.
#[test]
fn a_cell_is_filled_and_lined_as_the_rules_say() {
    let all = mesh(|_| {});
    let level = &all.levels[0];
    // The depth area hides what is under it, the zone does not.
    assert_eq!((level.opaque.len(), level.translucent.len()), (3, 3));
    let cover = |indices: &[u32]| {
        let colour = level.corners[indices[0] as usize].colour;
        all.colours[usize::from(colour)][3]
    };
    assert_eq!(cover(&level.opaque), 255);
    assert!(cover(&level.translucent) < 128, "{:?}", all.colours);
    // Of the coastline's edges, the one that is neither masked nor the limit of the data.
    assert_eq!(level.lines.len(), 1, "{:?}", all.left_out);
    assert_eq!(left_out(&all, "Date"), 2);
    assert_eq!(left_out(&all, "DisplayCategory"), 0);
    assert!(left_out(&all, "PointInstruction") > 0);
}

/// SPEC-0323, criterion 1: the settings of the request hold.
#[test]
fn hidden_layers_and_the_display_category_hold() {
    let all = mesh(|_| {});
    let less = mesh(|request| {
        request.hidden = vec![ChartLayer::Names, ChartLayer::Soundings];
    });
    assert!(left_out(&less, "PointInstruction") < left_out(&all, "PointInstruction"));
    assert_eq!(less.levels[0].corners.len(), 6);
    let base = mesh(|request| request.category = DisplayCategory::Base);
    assert!(
        left_out(&base, "DisplayCategory") > 0,
        "{:?}",
        base.left_out
    );
    // The depth area and the coastline are of the base.
    assert!(!base.levels[0].opaque.is_empty());
    assert_eq!(base.levels[0].lines.len(), 1);
}
