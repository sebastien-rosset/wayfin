//! SPEC-0218, criterion 9: any bytes as a permit file.

#![no_main]

use libfuzzer_sys::fuzz_target;

// Made-up credentials: a manufacturer, its key and a hardware identity.
fuzz_target!(|bytes: &[u8]| {
    chart_compiler::s63::fuzz_permits(bytes, *b"10", *b"10121", *b"12345");
});
