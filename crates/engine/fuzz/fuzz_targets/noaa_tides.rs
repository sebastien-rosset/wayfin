//! NOAA's answers about tide stations (SPEC-0256).
#![no_main]

libfuzzer_sys::fuzz_target!(|bytes: &[u8]| engine::fuzz_tide_documents(bytes));
