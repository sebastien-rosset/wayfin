//! A published SHA-256 line of any bytes is read or refused, never a panic (SPEC-0292).

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    engine::fuzz::published_hash(data);
});
