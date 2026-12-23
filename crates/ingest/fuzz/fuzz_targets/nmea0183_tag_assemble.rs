//! SPEC-0014 criteria 15 and 25: `tag::split` never panics and returns a suffix of its input, and an
//! `Assembler` keeps its bounds under any sequence of fragments. Run with
//! `cargo +nightly fuzz run nmea0183_tag_assemble` from `crates/ingest` (see ADR-0023).
//!
//! A random byte string almost never has a correct tag block checksum, so mode 1 gives the text a
//! correct one; mode 2 reads the bytes as a script of fragments for the assembler.

#![no_main]

use std::time::Duration;

use ingest::nmea0183::assemble::{Assembler, GroupKey, Limits, Outcome};
use ingest::nmea0183::checksum;
use ingest::nmea0183::message::TagGroupAssembler;
use ingest::nmea0183::tag::split;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some((&mode, rest)) = data.split_first() else {
        return;
    };
    match mode % 4 {
        // The text as it is.
        0 => {
            let Ok(text) = std::str::from_utf8(rest) else {
                return;
            };
            if let Ok(out) = split(text) {
                assert!(text.ends_with(out.sentence));
            }
        }
        // The text as the entries of a block with a correct checksum, in front of a sentence.
        1 => {
            let Ok(text) = std::str::from_utf8(rest) else {
                return;
            };
            let line = format!("\\{text}*{:02X}\\$GPGLL,,,,,,V*00", checksum(text));
            if let Ok(out) = split(&line) {
                assert!(line.ends_with(out.sentence));
            }
        }
        // Lines of a script, each given to the group assembler.
        3 => {
            let Ok(text) = std::str::from_utf8(rest) else {
                return;
            };
            let mut groups = TagGroupAssembler::new(Limits {
                max_groups: 4,
                timeout: Duration::from_millis(500),
            });
            for (seconds, block) in text.lines().enumerate() {
                let line = format!("\\{block}*{:02X}\\$GPGLL,,,,,,V*00", checksum(block));
                if let Ok(out) = split(&line) {
                    let _ = groups.push(Duration::from_secs(seconds as u64 / 4), &out);
                }
                assert!(groups.pending() <= 4);
            }
        }
        // Four bytes per fragment: time step, sequence, total, number.
        _ => {
            let mut assembler: Assembler<u8> = Assembler::new(Limits {
                max_groups: 4,
                timeout: Duration::from_millis(500),
            });
            let mut now: u64 = 1_000;
            for chunk in rest.chunks_exact(4) {
                let [step, sequence, total, number] = [chunk[0], chunk[1], chunk[2], chunk[3]];
                // The clock goes back when the high bit of the step is set.
                let delta = u64::from(step & 0x7f) * 10;
                now = if step & 0x80 != 0 {
                    now.saturating_sub(delta)
                } else {
                    now.saturating_add(delta)
                };
                let key = GroupKey {
                    talker: "GP".to_string(),
                    sentence_type: "VDM".to_string(),
                    sequence: (sequence & 0x80 == 0).then_some(sequence & 0x03),
                };
                let outcome =
                    assembler.push(Duration::from_millis(now), key, total, number, number);
                if let Outcome::Complete(parts) = outcome {
                    assert_eq!(parts.len(), usize::from(total));
                    assert!(parts.iter().copied().eq(1..=total));
                }
                assert!(assembler.pending() <= 4);
            }
        }
    }
});
