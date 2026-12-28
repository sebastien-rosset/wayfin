//! A routing profile document of any bytes is read or refused, never a panic (SPEC-0194).

#![no_main]

use libfuzzer_sys::fuzz_target;
use route::profile::read;

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        let _ = read("fuzz", text);
    }
});
