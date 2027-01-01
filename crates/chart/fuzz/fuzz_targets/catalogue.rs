//! SPEC-0285, criterion 1: reading a chart catalogue does not panic.
#![no_main]

libfuzzer_sys::fuzz_target!(|bytes: &[u8]| {
    let _ = chart::catalogue::read(bytes);
});
