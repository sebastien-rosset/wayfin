//! SPEC-0198, criterion 6: reading a line of the compiler's report never panics, and a line that
//! reads is written so that it reads the same again.

#![no_main]

use chart::report::{read, write};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|text: &str| {
    if let Some(line) = read(text) {
        assert_eq!(read(&write(&line)).as_ref(), Some(&line));
    }
});
