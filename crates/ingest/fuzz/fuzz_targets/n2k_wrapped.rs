//! SPEC-0094 criterion 3: a line that carries NMEA 2000 never panics, also when its checksum is right. Run
//! with `cargo +nightly fuzz run n2k_wrapped` from `crates/ingest` (see ADR-0023).

#![no_main]

use std::time::Duration;

use ingest::mapping::Origin;
use ingest::n2k::wrapped::parse_wrapped;
use ingest::nmea0183::checksum;
use ingest::receive::Sentences;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let mut lines = Sentences::new(Origin::new("fuzz"));
    for (number, line) in text.split('\n').enumerate() {
        let _ = parse_wrapped(line);
        // Past the checksum, so that the fields are reached.
        for address in ["MXPGN", "PCDIN"] {
            let body = format!("{address},{line}");
            let sentence = format!("${body}*{:02X}", checksum(&body));
            let _ = parse_wrapped(&sentence);
            let _ = lines.receive(Duration::from_secs(number as u64), sentence.as_bytes());
        }
    }
});
