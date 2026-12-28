//! SPEC-0051 criterion 2: a received line never panics, and accepted lines give entries of their
//! connection, also through the receiver of a connection, which keeps state (SPEC-0073). Run with
//! `cargo +nightly fuzz run receive` from `crates/ingest` (see ADR-0023).
//!
//! Also SPEC-0181 criterion 11, SPEC-0182 criterion 12 and SPEC-0183 criterion 6.

#![no_main]

use std::time::Duration;

use ingest::mapping::Origin;
use ingest::mapping::assigned::Assignment;
use ingest::receive::{Received, Sentences, receive};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(entries) = receive(data, &Origin::new("fuzz")) {
        assert!(!entries.is_empty());
        for entry in entries {
            assert!(entry.source.as_str().starts_with("nmea0183:fuzz:"));
        }
    }
    // The same input as many lines, each at a time taken from its length.
    let assigned = Assignment::new('C', "T", "environment.inside.temperature");
    let mut lines = Sentences::with_assigned(Origin::new("fuzz"), assigned.into_iter().collect());
    let mut at = Duration::ZERO;
    for line in data.split(|&byte| byte == b'\n') {
        at += Duration::from_secs(line.len() as u64 % 41);
        if let Ok(Received::Values(entries)) = lines.receive(at, line) {
            for entry in entries {
                let source = entry.source.as_str();
                // A sentence may carry NMEA 2000 (SPEC-0094).
                assert!(
                    source.starts_with("nmea0183:fuzz:") || source.starts_with("nmea2000:fuzz:")
                );
            }
        }
    }
});
