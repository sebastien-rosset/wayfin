//! SPEC-0020 criteria 9 and 13: the line framer, the baud detector and the connection policy never
//! panic and keep their bounds. Run with `cargo +nightly fuzz run stream_frame` from `crates/ingest`
//! (see ADR-0023).
//!
//! The first byte sets the chunk size (1 to 64). The rest is the stream: it is framed, every line goes
//! through `validate` and `parse`, the same bytes drive a baud detector, and the bytes also pick the
//! events of a link.

#![no_main]

use std::time::Duration;

use ingest::nmea0183::parse::parse;
use ingest::nmea0183::validate;
use ingest::stream::baud::{BaudConfig, BaudDetector, Verdict};
use ingest::stream::frame::{Framing, LineFramer, MAX_BINARY_FRAME_LEN, MAX_LINE_LEN};
use ingest::stream::link::{Action, Link, LinkPolicy};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some((&size, stream)) = data.split_first() else {
        return;
    };
    let size = usize::from(size % 64) + 1;

    // SPEC-0116 criterion 7: the framing of a binary log keeps the bound of a binary frame.
    let mut records = LineFramer::with_framing(Framing::ActisenseLog);
    for chunk in stream.chunks(size) {
        records.push(chunk, |frame| assert!(frame.len() <= MAX_BINARY_FRAME_LEN));
        assert!(records.buffered() <= MAX_BINARY_FRAME_LEN);
    }

    let mut framer = LineFramer::new();
    let mut detector = BaudDetector::new(BaudConfig::default(), None);
    let mut now = Duration::ZERO;
    for chunk in stream.chunks(size) {
        framer.push(chunk, |line| {
            assert!(!line.is_empty() && line.len() < MAX_LINE_LEN);
            assert!(matches!(line[0], b'$' | b'!' | b'\\'));
            if let Ok(text) = std::str::from_utf8(line) {
                if validate(text).is_ok() {
                    let _ = parse(text);
                }
            }
        });
        assert!(framer.buffered() <= MAX_LINE_LEN);

        now += Duration::from_millis(u64::from(chunk[0]) * 20);
        if let Verdict::Locked(rate) = detector.observe(now, chunk) {
            assert_eq!(rate, detector.current());
        }
    }
    framer.finish(|line| assert!(line.len() < MAX_LINE_LEN));
    assert_eq!(framer.buffered(), 0);

    // Events of a link, one byte each: the low bits pick the event, the rest is the time step and jitter.
    let mut link = Link::new(LinkPolicy::default());
    let mut now = Duration::ZERO;
    for &byte in stream {
        now += Duration::from_millis(u64::from(byte >> 3) * 700);
        match byte & 7 {
            0 => {
                if let Action::WaitUntil(until) = link.poll(now) {
                    assert!(until >= Duration::ZERO);
                }
            }
            1 => link.opened(now),
            2 => link.open_failed(now, u32::from(byte) * 16_777_259),
            3 => link.data(now),
            4 => link.lost(now, u32::from(byte)),
            _ => {
                let _ = link.poll(now);
            }
        }
    }
});
