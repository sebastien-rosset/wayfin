//! SPEC-0016 criterion 18: the GSV and RTE assemblers keep their bounds under any sequence of
//! sentences. Run with `cargo +nightly fuzz run nmea0183_message` from `crates/ingest` (see
//! ADR-0023).
//!
//! The input is read as lines. Each gets a correct checksum, so the decoder sees the text and not a
//! checksum error; a GSV, RTE or R00 that decodes goes to the assemblers. The time between lines is
//! taken from the line itself, and goes back when the line starts with a minus sign.

#![no_main]

use std::time::Duration;

use ingest::nmea0183::assemble::Limits;
use ingest::nmea0183::checksum;
use ingest::nmea0183::message::{Assembled, GsvAssembler, RouteAssembler};
use ingest::nmea0183::parse::{Sentence, parse};
use libfuzzer_sys::fuzz_target;

/// Most satellites a group can hold: nine sentences of twelve blocks (SPEC-0016, Decision 5).
const MOST_SATELLITES: usize = 9 * 12;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let limits = Limits {
        max_groups: 4,
        timeout: Duration::from_millis(500),
    };
    let mut gsv = GsvAssembler::new(limits);
    let mut route = RouteAssembler::new(limits);
    let mut now: u64 = 1_000;
    for line in text.lines().take(200) {
        let delta = (line.len() as u64) * 37;
        now = if line.starts_with('-') {
            now.saturating_sub(delta)
        } else {
            now.saturating_add(delta)
        };
        let at = Duration::from_millis(now);
        let framed = format!("${line}*{:02X}", checksum(line));
        match parse(&framed) {
            Ok(Sentence::Gsv(sentence)) => {
                if let Assembled::Complete(all) = gsv.push(at, sentence) {
                    assert!(all.satellites.len() <= MOST_SATELLITES);
                }
            }
            Ok(Sentence::Rte(sentence)) => {
                let _ = route.push(at, sentence);
            }
            _ => {}
        }
        assert!(gsv.pending() <= 4 && route.pending() <= 4);
    }
});
