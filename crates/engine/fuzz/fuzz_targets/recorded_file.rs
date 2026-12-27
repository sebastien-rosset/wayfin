//! Any bytes as a recorded file whose times are corrected (SPEC-0156).

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    engine::fuzz::recorded_file(data);
});
