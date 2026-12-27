//! SPEC-0027 criterion 13: reading bits, converting units and decoding a payload with the generated
//! definitions never panic and keep their bounds. Run with `cargo +nightly fuzz run n2k_decode` from
//! `crates/ingest` (see ADR-0023).
//!
//! The first three bytes choose a PGN (18 bits) and three arguments for `read_bits`; the rest is the
//! payload. Every definition's number is also decoded with the payload, so that the definitions with
//! strings (SPEC-0042) are reached without the fuzzer having to find their numbers: every text is a
//! `String`, and the fields stay within the bound.

#![no_main]

use ingest::n2k::pgn::{all_definitions, decode, read_bits, to_si, Value, MAX_REPEATS};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let [a, b, c, d, e, payload @ ..] = data else {
        return;
    };
    let pgn = u32::from_le_bytes([*a, *b, *c, 0]) & 0x3FFFF;
    let offset = usize::from(*d) * 3;
    let length = usize::from(*e & 0x7F);
    let _ = read_bits(payload, offset, length, *e & 0x80 != 0);

    let numbers = core::iter::once(pgn).chain(all_definitions().iter().map(|d| d.pgn));
    for number in numbers {
        let Some(decoded) = decode(number, payload) else {
            continue;
        };
        // A set inside a set repeats in each repetition of it (SPEC-0177).
        let inner = decoded.definition.repeat.and_then(|r| r.inner);
        let times = inner.map_or(1, |_| MAX_REPEATS);
        assert!(decoded.fields.len() <= decoded.definition.fields.len() * (MAX_REPEATS + 1) * times);
        for field in &decoded.fields {
            let _ = to_si(field.unit);
            let _ = decoded.name(field);
            assert!(field.set_bits().count() <= 64);
            match &field.value {
                Value::Number(n) => assert!(n.is_finite()),
                Value::Text(text) => assert!(text.len() <= payload.len() * 3),
                _ => {}
            }
        }
    }
    if let Ok(text) = std::str::from_utf8(payload) {
        let _ = to_si(text);
    }
});
