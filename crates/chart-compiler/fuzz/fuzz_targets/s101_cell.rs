//! Any bytes as an S-101 base cell: the reader returns, never panics, and gives the same answer
//! twice.

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    let first = chart_compiler::s101::read_cell(bytes, None, &[]);
    assert_eq!(first, chart_compiler::s101::read_cell(bytes, None, &[]));
});
