//! SPEC-0195: the index of whatever geometry a store holds.

#![no_main]

use chart::index::{Hazard, Index};
use chart::model::{Class, Header, Value};
use chart::pieces::{Piece, decode};
use chart::query::Stored;
use chart::record;
use engine_api::Area;
use geodesy::Position;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: (u8, &[u8], Vec<(u8, Vec<u8>)>)| {
    let (cell_usage, stored, shapes) = input;
    let Some(record) = record::decode(stored) else {
        return;
    };
    let pieces: Vec<(Class, [Piece; 1])> = shapes
        .iter()
        .take(16)
        .filter_map(|(class, shape)| {
            let piece = Piece {
                shape: decode(shape)?,
                quality: Default::default(),
            };
            Some((Class::ALL[usize::from(*class) % Class::ALL.len()], [piece]))
        })
        .collect();
    let features: Vec<Stored<'_>> = pieces
        .iter()
        .enumerate()
        .map(|(place, (class, pieces))| Stored {
            cell: "A",
            place,
            class: *class,
            record: &record,
            pieces,
        })
        .collect();
    let cells = [Header {
        name: "A".into(),
        agency: 1,
        edition: 1,
        update: 0,
        issued: (2026, 1, 1),
        behind: None,
        usage: Value::Given(cell_usage),
        scale: Value::Unknown,
        vertical_datum: Value::Unknown,
        sounding_datum: Value::Unknown,
        signing: Default::default(),
    }];
    let area = Area {
        south: -0.5,
        north: 0.5,
        west: -0.5,
        east: 0.5,
    };
    let Ok(index) = Index::build(&area, &features, &cells) else {
        return;
    };
    let Ok(here) = Position::from_degrees(0.0, 0.0) else {
        return;
    };
    let _ = index.distance(here, here, Hazard::Land, 1_000.0);
    let _ = index.gates();
    for triangle in index.triangles() {
        assert!(triangle.neighbours.iter().flatten().all(|&n| (n as usize) < index.triangles().len()));
    }
});
