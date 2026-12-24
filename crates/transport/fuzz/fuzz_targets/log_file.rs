//! Any bytes as a log file, gzip or not, are replayed or refused, never a panic (SPEC-0102).

#![no_main]

use std::io::Read;

use ingest::stream::replay::{DEFAULT_GAP, Speed};
use libfuzzer_sys::fuzz_target;
use transport::file::LogFile;

fuzz_target!(|data: &[u8]| {
    let log = LogFile::new("", Speed::Unpaced, DEFAULT_GAP);
    let Ok(mut reader) = log.reader(data) else {
        return;
    };
    let mut buffer = [0; 4096];
    // A small input can unpack to a great deal; 4 MiB is enough of it.
    let mut left = 4 << 20;
    while let Ok(read @ 1..) = reader.read(&mut buffer) {
        left -= read.min(left);
        if left == 0 {
            break;
        }
    }
});
