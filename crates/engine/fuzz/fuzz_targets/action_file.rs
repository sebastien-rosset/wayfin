//! A rule document of any bytes is read or refused, never a panic (SPEC-0101).

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        let _ = engine::actions::documents::read("fuzz", text);
    }
});
