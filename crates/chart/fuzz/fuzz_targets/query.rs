//! SPEC-0191, criterion 12: the answers over whatever a store holds, at any place.

#![no_main]

use chart::model::{Class, Value};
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
    let answer = depth(position, Distance::from_metres(within), &[feature], &[]);
    assert!(answer.sources.iter().all(|s| s.distance.metres() <= within));
    let mut record = record.clone();
    record.values.coverage_category = Value::Given(1);
    let coverage = Stored {
        class: Class::Coverage,
        record: &record,
        ..feature
    };
    let _ = area_answer(&search_box(position, within), &[coverage], &[], None);
});
