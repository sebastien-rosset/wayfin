//! SPEC-0191, criterion 12: the answers over whatever a store holds, at any place.

#![no_main]

use chart::model::{Class, Header, Value};
use chart::pieces::{Piece, decode};
use chart::query::{Stored, area_answer, depth, marks, search_box};
use chart::record;
use engine_api::Distance;
use geodesy::Position;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: (f64, f64, f64, u8, &[u8], &[u8])| {
    let (latitude, longitude, within, class, stored, shape) = input;
    let Ok(position) = Position::from_degrees(latitude, longitude) else {
        return;
    };
    if !(0.0..=10_000.0).contains(&within) {
        return;
    }
    let (Some(record), Some(shape)) = (record::decode(stored), decode(shape)) else {
        return;
    };
    let pieces = [Piece {
        shape,
        quality: Default::default(),
    }];
    let feature = Stored {
        cell: "A",
        place: 0,
        class: Class::ALL[usize::from(class) % Class::ALL.len()],
        record: &record,
        pieces: &pieces,
    };
    let _ = marks(&record.attributes);
    let cells = [Header {
        name: "A".into(),
        agency: 1,
        edition: 1,
        update: 0,
        issued: (2026, 1, 1),
        behind: None,
        usage: Value::Unknown,
        scale: Value::Unknown,
        vertical_datum: Value::Unknown,
        sounding_datum: Value::Unknown,
        signing: Default::default(),
    }];
    let answer = depth(position, Distance::from_metres(within), &[feature], &[]);
    assert!(answer.sources.iter().all(|s| s.distance.metres() <= within));
    let mut record = record.clone();
    record.values.coverage_category = Value::Given(1);
    let coverage = Stored {
        class: Class::Coverage,
        record: &record,
        ..feature
    };
    let area = search_box(position, within);
    let _ = area_answer(&area, &[coverage, feature], &cells, None);
    let answer = depth(position, Distance::from_metres(within), &[coverage, feature], &cells);
    assert!(answer.sources.iter().all(|s| s.depth.is_none_or(f64::is_finite)));
});
