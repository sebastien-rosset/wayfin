//! SPEC-0051 criterion 2: a received line never panics, and accepted lines give entries of their
//! connection. Run with `cargo +nightly fuzz run receive` from `crates/ingest` (see ADR-0023).

#![no_main]

use ingest::mapping::Origin;
use ingest::receive::receive;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(entries) = receive(data, &Origin::new("fuzz")) {
        assert!(!entries.is_empty());
        for entry in entries {
            assert!(entry.source.as_str().starts_with("nmea0183:fuzz:"));
        }
    }
});
