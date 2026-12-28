//! SPEC-0024 criterion 17: the identifier, the fast-packet assembler and the three gateway line
//! parsers never panic and keep their bounds. Run with `cargo +nightly fuzz run n2k_lines` from
//! `crates/ingest` (see ADR-0023).
//!
//! The input is used two ways: as a line for the three parsers, and as a stream of frames (an
//! identifier of four bytes, a length and up to eight data bytes each) for the assembler, with every
//! PGN treated as fast so that the reassembly paths are reached. Identifiers with the top bit of the
//! first word set are made transport protocol frames, so that its paths are reached too (SPEC-0192).

#![no_main]

use std::time::Duration;

use ingest::n2k::fast::{FastPacketAssembler, Limits, Reassembled};
use ingest::n2k::gateway::{parse_actisense_ascii, parse_ikonvert, parse_yacht_devices_raw};
use ingest::n2k::transport::{CONNECTION, DATA, MAX_TRANSPORT_LEN};
use ingest::n2k::{CanId, Frame};
use libfuzzer_sys::fuzz_target;

fn every_pgn(_: u32) -> bool {
    true
}

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        let _ = parse_yacht_devices_raw(text);
        let _ = parse_actisense_ascii(text);
        let _ = parse_ikonvert(text);
    }

    let limits = Limits::default();
    let mut assembler = FastPacketAssembler::new(limits, every_pgn);
    let mut now = Duration::ZERO;
    let mut rest = data;
    while let [a, b, c, d, len, tail @ ..] = rest {
        let raw = u32::from_le_bytes([*a, *b, *c, *d]);
        let take = usize::from(*len % 10).min(tail.len());
        let (bytes, after) = tail.split_at(take);
        rest = after;
        now += Duration::from_millis(u64::from(*len) * 5);
        let mut raw_id = raw & CanId::MAX;
        if raw & 0x8000_0000 != 0 {
            let pgn = if raw & 0x4000_0000 != 0 { DATA } else { CONNECTION };
            // Keep the priority, the source and the destination.
            raw_id = (raw & 0x1C00_FFFF) | (pgn << 8);
        }
        let Some(id) = CanId::new(raw_id) else {
            continue;
        };
        let _ = (id.priority(), id.pgn(), id.source(), id.destination());
        let Some(frame) = Frame::new(id, bytes) else {
            continue;
        };
        if let Reassembled::Message(message) = assembler.push(now, frame) {
            assert!(message.data.len() <= MAX_TRANSPORT_LEN);
        }
        assert!(assembler.open() <= limits.max_messages);
        assert!(assembler.transport_open() <= limits.max_messages);
    }
});
