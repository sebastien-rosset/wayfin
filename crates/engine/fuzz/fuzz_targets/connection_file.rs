//! SPEC-0077, criterion 2: no id and no bytes make reading a connection document panic.

#![no_main]

use engine::inputs::documents::read;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: (&str, &str)| {
    let (id, text) = input;
    let _ = read(id, text);
    let _ = read("a", text);
});
