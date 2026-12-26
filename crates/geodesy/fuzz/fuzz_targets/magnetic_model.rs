//! SPEC-0148 criterion 5: no bytes make the reader of a coefficient file panic, and a model that
//! reads gives finite answers. Run with `cargo +nightly fuzz run magnetic_model` from
//! `crates/geodesy`.

#![no_main]

use geodesy::magnetic::{Date, Model};
use geodesy::{Distance, Position};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(model) = Model::read(data) else {
        return;
    };
    let date = Date::from_year(model.epoch() + 1.0);
    for latitude in [-90.0, 0.0, 45.0, 90.0] {
        let (Ok(position), Some(date)) = (Position::from_degrees(latitude, 10.0), date) else {
            continue;
        };
        if let Ok(found) = model.variation(position, Distance::ZERO, date) {
            assert!(found.variation.radians().is_finite());
            assert!(found.horizontal_intensity.is_finite());
            assert!(found.uncertainty.radians().is_finite());
        }
    }
});
