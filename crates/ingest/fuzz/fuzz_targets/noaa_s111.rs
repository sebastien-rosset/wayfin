#![no_main]

use libfuzzer_sys::fuzz_target;

// SPEC-0281, criterion 7.
fuzz_target!(|bytes: &[u8]| {
    let _ = ingest::noaa_s111::catalogue(bytes);
    let _ = ingest::noaa_s111::hours(bytes);
});
