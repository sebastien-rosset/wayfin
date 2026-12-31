//! Drawing instructions and the files of a portrayal catalogue, any bytes (SPEC-0270).

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| chart::portray::fuzz_portray(bytes));
