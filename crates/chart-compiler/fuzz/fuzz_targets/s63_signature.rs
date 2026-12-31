//! SPEC-0218, criterion 9: any bytes as a certificate, a signature file and a cell file.

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    let (bytes, rest) = bytes.split_at(bytes.len() / 2);
    // A made-up cell key.
    chart_compiler::s63::fuzz_protected(bytes, rest, b"12345");
});
