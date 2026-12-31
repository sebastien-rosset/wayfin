#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    if chart_compiler::geotiff::is_tiff(bytes) {
        let _ = chart_compiler::geotiff::pyramid(bytes.to_vec(), "fuzzed");
    }
});
