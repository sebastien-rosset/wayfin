//! SPEC-0218, criterion 9: any bytes as a product listing.

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    chart_compiler::s63::fuzz_products(bytes);
});
