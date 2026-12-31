//! SPEC-0222: any bytes read as the index of an ECMWF file.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| engine::fuzz_forecast_index(bytes));
