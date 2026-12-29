//! Any bytes as an S-100 exchange catalogue: the reader returns, and never panics.

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    let _ = chart_compiler::s100::catalogue::read_catalogue(bytes);
});
