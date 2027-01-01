//! Any bytes as the `.store` file of a secret (SPEC-0311, criterion 8).

#![no_main]

libfuzzer_sys::fuzz_target!(|bytes: &[u8]| {
    let _ = secrets::stored(bytes);
});
