//! SPEC-0149 criterion 7: writing never panics, and what is written reads back. Run with
//! `cargo +nightly fuzz run n2k_encode` from `crates/ingest` (see ADR-0023).

#![no_main]

#[path = "../../tests/support/encode_payload_oracle.rs"]
mod oracle;

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let [a, b, c, payload @ ..] = data else {
        return;
    };
    let pgn = u32::from_le_bytes([*a, *b, *c, 0]) & 0x3_FFFF;
    oracle::check(pgn, payload);
    oracle::check_values(pgn, payload);
});
