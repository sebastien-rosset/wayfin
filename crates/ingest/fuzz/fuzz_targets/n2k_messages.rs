//! SPEC-0128 criterion 5: a message of any payload never panics. Run with
//! `cargo +nightly fuzz run n2k_messages` from `crates/ingest` (see ADR-0023).
//!
//! The first two bytes pick a definition; the rest is the payload, with the values that make it that
//! definition written over it.

#![no_main]

use ingest::n2k::typed::messages::MESSAGES;
use ingest::n2k::typed::typed;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let [a, b, rest @ ..] = data else {
        return;
    };
    let (pgn, _, matched) = MESSAGES[usize::from(u16::from_le_bytes([*a, *b])) % MESSAGES.len()];
    let mut payload = rest.to_vec();
    for &(offset, bits, value) in matched {
        for i in 0..usize::from(bits) {
            let at = usize::from(offset) + i;
            if let Some(byte) = payload.get_mut(at / 8) {
                *byte &= !(1 << (at % 8));
                *byte |= (((value >> i) & 1) as u8) << (at % 8);
            }
        }
    }
    let _ = typed(pgn, &payload);
});
