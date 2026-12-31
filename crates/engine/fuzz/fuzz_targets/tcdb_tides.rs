//! Open Waters' database of tide stations (SPEC-0257).
#![no_main]

libfuzzer_sys::fuzz_target!(|bytes: &[u8]| engine::fuzz_tide_database(bytes));
