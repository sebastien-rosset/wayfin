//! SPEC-0208, criterion 9: unpacking any bytes does not panic and holds no more than asked.

#![no_main]

use chart_compiler::s100::archive::unpack;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    const MOST: usize = 1 << 16;
    if let Some(file) = unpack(bytes, MOST) {
        assert!(file.len() <= MOST);
    }
});
