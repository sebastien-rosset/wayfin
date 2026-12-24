//! Any bytes as a file of a summary recording (SPEC-0105, criterion 9).

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    engine::fuzz::summary_file(data);
});
