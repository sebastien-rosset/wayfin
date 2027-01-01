//! Any bytes as an answer of systemd's credential service (SPEC-0311, criterion 10).

#![no_main]

#[cfg(target_os = "linux")]
libfuzzer_sys::fuzz_target!(|bytes: &[u8]| secrets::fuzz_reply(bytes));

#[cfg(not(target_os = "linux"))]
libfuzzer_sys::fuzz_target!(|_bytes: &[u8]| {});
