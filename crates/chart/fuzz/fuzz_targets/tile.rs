#![no_main]

use libfuzzer_sys::fuzz_target;

// A stored tile is read without a panic (SPEC-0322).
fuzz_target!(|bytes: &[u8]| {
    let _ = chart::tiles::decode(bytes);
});
