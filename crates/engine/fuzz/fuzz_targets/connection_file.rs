//! SPEC-0077, criterion 2: no id and no bytes make reading a connection document panic.

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: (&str, &str)| {
    let (id, text) = input;
    engine::fuzz::connection_file(id, text);
    engine::fuzz::connection_file("a", text);
});
