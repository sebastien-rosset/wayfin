//! The document of the anchor watch is hostile input: any bytes must be read or refused without a
//! panic (SPEC-0106, criterion 11).

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        engine::fuzz::anchor_file(text);
    }
});
