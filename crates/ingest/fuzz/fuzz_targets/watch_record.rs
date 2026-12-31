//! What a watch writes over Bluetooth, several writes run together (SPEC-0232).
#![no_main]

use ingest::watch::{LENGTH, Received, Record};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let mut received = Received::default();
    for write in data.chunks(LENGTH) {
        if let Ok(record) = Record::parse(write) {
            received.take(&record);
            let _ = received.confirmation(record.watch);
        }
    }
});
