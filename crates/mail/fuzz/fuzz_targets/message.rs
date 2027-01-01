//! Any bytes as a received message (SPEC-0287).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = mail::message::read(data);
});
