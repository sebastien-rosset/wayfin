//! SPEC-0293 criterion 11: no text makes the reader of a time panic.

#![no_main]

use engine_api::When;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        let _ = text.parse::<When>();
    }
});
