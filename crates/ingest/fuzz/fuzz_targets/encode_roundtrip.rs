//! SPEC-0022 criterion 10: the encoders never panic, and what they write is a valid sentence that the
//! decoder reads back as the same values. Run with `cargo +nightly fuzz run encode_roundtrip` from
//! `crates/ingest` (see ADR-0023).
//!
//! The input is decoded as any sentence would be; every output sentence that decodes is written again
//! with the talker of a plotter, and the result is decoded, compared and written once more.

#![no_main]

#[path = "../../tests/support/encode_oracle.rs"]
mod encode_oracle;

use ingest::nmea0183::parse::parse;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    if let Ok(sentence) = parse(text) {
        encode_oracle::check(&sentence);
    }
});
