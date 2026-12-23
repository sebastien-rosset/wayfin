//! SPEC-0016 criterion 18, SPEC-0018 criterion 5 and SPEC-0078 criterion 12: the GSV, RTE, TXT and DSC assemblers keep
//! their bounds under any sequence of sentences. Run with `cargo +nightly fuzz run nmea0183_message` from `crates/ingest` (see
//! ADR-0023).
//!
//! The input is read as lines. Each gets a correct checksum, so the decoder sees the text and not a
//! checksum error; a GSV, RTE, R00, TXT, DSC or DSE that decodes goes to the assemblers. The time between lines is
//! taken from the line itself, and goes back when the line starts with a minus sign.

#![no_main]

use std::time::Duration;

use ingest::nmea0183::assemble::Limits;
use ingest::nmea0183::checksum;
use ingest::nmea0183::dsc::DscAssembler;
use ingest::nmea0183::message::{Assembled, GsvAssembler, RouteAssembler, TextAssembler};
use ingest::nmea0183::parse::{Sentence, parse};
use libfuzzer_sys::fuzz_target;

/// Most satellites a group can hold: nine sentences of twelve blocks (SPEC-0016, Decision 5).
const MOST_SATELLITES: usize = 9 * 12;

/// Most text a message can hold: 99 sentences of at most 252 characters (SPEC-0018, Decision 2).
const MOST_TEXT: usize = 99 * 252;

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
    let mut texts = TextAssembler::new(limits);
    let mut calls = DscAssembler::new(limits);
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
            Ok(Sentence::Txt(sentence)) => {
                if let Assembled::Complete(all) = texts.push(at, sentence) {
                    // Nine pieces at most of what one sentence can hold (SPEC-0018, Decision 2).
                    assert!(all.text.map_or(0, |t| t.len()) <= MOST_TEXT);
                }
            }
            Ok(Sentence::Dsc(sentence)) => {
                let _ = calls.push_call(at, sentence);
            }
            Ok(Sentence::Dse(sentence)) => {
                for set in &sentence.sets {
                    let _ = set.value();
                }
                let _ = calls.push_expansion(at, sentence);
            }
            _ => {}
        }
        assert!(gsv.pending() <= 4 && route.pending() <= 4 && texts.pending() <= 4);
        assert!(calls.pending() <= 4);
    }
});
