//! SPEC-0019 criterion 22: the AIS bits, the armoring and the message decoder never panic and keep
//! their bounds. Run with `cargo +nightly fuzz run ais_decode` from `crates/ingest` (see ADR-0023).
//!
//! The input is used three ways: as bits (a message of any length, whose first six bits are its
//! type), as an armored payload with the first byte as the fill count, and as lines for the
//! assembler, each with a correct checksum so that the decoder sees the text.

#![no_main]

use std::time::Duration;

use ingest::nmea0183::ais::{AisMessage, Bits, decode, unarmor};
use ingest::nmea0183::assemble::Limits;
use ingest::nmea0183::checksum;
use ingest::nmea0183::message::{AisAssembler, Assembled};
use ingest::nmea0183::parse::{Sentence, parse};
use libfuzzer_sys::fuzz_target;

/// Most bits an assembled message can have: nine sentences of at most 256 characters (SPEC-0019).
const MOST_BITS: usize = 9 * 256 * 6;

/// Decodes a message, and reads what a beacon says in it.
fn read(bits: &Bits) {
    if let Ok(AisMessage::SafetyBroadcast(message)) = decode(bits) {
        let _ = message.beacon_state();
        let _ = message.epirb_hex_id();
    }
}

fuzz_target!(|data: &[u8]| {
    // As bits.
    let bits = Bits::from_bits(
        data.iter()
            .flat_map(|byte| (0..8).map(move |shift| byte >> shift & 1 == 1)),
    );
    read(&bits);
    for (start, len) in [(0, 6), (3, 30), (37, 64), (100, 65), (1000, 12)] {
        let _ = bits.unsigned(start, len);
        let _ = bits.signed(start, len);
        let _ = bits.text(start, len);
    }

    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    // As a payload.
    if let Some((first, rest)) = data.split_first() {
        if let Ok(payload) = std::str::from_utf8(rest) {
            if let Ok(bits) = unarmor(payload, first % 8) {
                assert!(bits.len() <= payload.len() * 6);
                read(&bits);
            }
        }
    }
    // As sentences.
    let mut assembler = AisAssembler::new(Limits {
        max_groups: 4,
        timeout: Duration::from_millis(500),
    });
    let mut now: u64 = 1_000;
    for line in text.lines().take(200) {
        let delta = (line.len() as u64) * 37;
        now = if line.starts_with('-') {
            now.saturating_sub(delta)
        } else {
            now.saturating_add(delta)
        };
        let framed = format!("!{line}*{:02X}", checksum(line));
        if let Ok(Sentence::Vdm(sentence)) = parse(&framed) {
            if let Assembled::Complete(frame) = assembler.push(Duration::from_millis(now), sentence)
            {
                assert!(frame.bits.len() <= MOST_BITS);
                read(&frame.bits);
            }
        }
        assert!(assembler.pending() <= 4);
    }
});
