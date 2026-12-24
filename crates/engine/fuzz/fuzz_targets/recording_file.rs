//! A recording document of any bytes is read or refused, never a panic (SPEC-0095).

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        let _ = engine::recording::documents::read("fuzz", text);
    }
});
