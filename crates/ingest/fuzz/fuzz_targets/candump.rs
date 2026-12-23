//! SPEC-0087 criteria 11 and 12: reading any line never panics, and a frame that was read and can be
//! written reads back. Run with `cargo +nightly fuzz run candump` from `crates/ingest` (see ADR-0023).

#![no_main]

use ingest::n2k::candump::{CandumpLine, parse_candump, write_line};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    for bytes in data.split(|&b| b == b'\n') {
        let Ok(text) = std::str::from_utf8(bytes) else {
            continue;
        };
        let Ok(CandumpLine::Frame(line)) = parse_candump(text) else {
            continue;
        };
        let (Some(time), Some(interface)) = (line.time, line.interface) else {
            continue;
        };
        let Some(written) = write_line(time, interface, &line.frame) else {
            continue;
        };
        let Ok(CandumpLine::Frame(again)) = parse_candump(&written) else {
            panic!("a written line is not read: {written}");
        };
        assert_eq!(again.frame, line.frame);
        assert_eq!(again.interface, line.interface);
        assert_eq!(again.time.map(|t| t.as_micros()), Some(time.as_micros()));
    }
});
