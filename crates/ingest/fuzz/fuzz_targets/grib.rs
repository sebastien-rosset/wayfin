//! Any bytes as a GRIB2 file (SPEC-0219, criterion 9). The limit of points is small, so that a
//! field that claims many points does not use the fuzzer's time and memory.
#![no_main]

use ingest::grib::{Limits, heading, read_with};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let limits = Limits {
        points: 100_000,
        ..Limits::default()
    };
    let _ = heading(data);
    let Ok(forecast) = read_with(data, limits) else {
        return;
    };
    let _ = forecast.skipped();
    for field in forecast.fields() {
        let Ok(field) = field else { break };
        assert_eq!(field.values.len(), field.grid.rows * field.grid.columns);
        let _ = field.grid.position(0, 0);
    }
});
