//! Fuzz what a client sends: request heads and messages of the stream (SPEC-0165, criterion 17).

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| signalk::fuzz::connection(bytes));
