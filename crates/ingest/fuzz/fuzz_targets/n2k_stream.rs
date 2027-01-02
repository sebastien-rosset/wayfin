//! SPEC-0025 criterion 14: bytes in any chunks through the text framer and a reader of each gateway
//! format never panic and keep their bounds. Run with `cargo +nightly fuzz run n2k_stream` from
//! `crates/ingest` (see ADR-0023).
//!
//! The first byte chooses the chunk size, so the same bytes reach the framer in different pieces.

#![no_main]

use std::time::Duration;

use ingest::n2k::fast::Limits;
use ingest::n2k::stream::{GatewayFormat, GatewayReader};
use ingest::n2k::transport::MAX_TRANSPORT_LEN;
use ingest::stream::frame::{Framing, LineFramer, MAX_BINARY_FRAME_LEN, MAX_LINE_LEN};
use libfuzzer_sys::fuzz_target;

fn every_pgn(_: u32) -> bool {
    true
}

fuzz_target!(|data: &[u8]| {
    let Some((first, bytes)) = data.split_first() else {
        return;
    };
    let size = usize::from(*first % 64) + 1;
    let limits = Limits::default();
    for format in [
        GatewayFormat::YachtDevicesRaw,
        GatewayFormat::ActisenseAscii,
        GatewayFormat::Ikonvert,
        GatewayFormat::Candump,
        GatewayFormat::ActisenseBinary,
    ] {
        let (framing, bound) = if format == GatewayFormat::ActisenseBinary {
            (Framing::ActisenseBinary, MAX_BINARY_FRAME_LEN)
        } else {
            (Framing::Text, MAX_LINE_LEN)
        };
        let mut framer = LineFramer::with_framing(framing);
        let mut reader = GatewayReader::new(format, limits, every_pgn);
        let mut now = Duration::ZERO;
        for chunk in bytes.chunks(size) {
            now += Duration::from_millis(7);
            framer.push(chunk, |line| {
                if let Some(message) = reader.line(now, line) {
                    assert!(message.data.len() <= MAX_TRANSPORT_LEN);
                }
            });
            assert!(framer.buffered() <= bound);
            assert!(reader.open() <= limits.max_messages);
        }
        framer.finish(|line| {
            let _ = reader.line(now, line);
        });
    }
});
