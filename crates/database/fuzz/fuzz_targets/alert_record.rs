//! Any bytes as a saved alert (SPEC-0214): no panic, and what is read is written back as the same.

#![no_main]

use database::alerts::{decode, encode};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let Some(alert) = decode(text) else {
        return;
    };
    let written = encode(&alert);
    // Compared as text: a value that is not a number is never equal to itself.
    assert_eq!(decode(&written).map(|again| encode(&again)), Some(written));
});
