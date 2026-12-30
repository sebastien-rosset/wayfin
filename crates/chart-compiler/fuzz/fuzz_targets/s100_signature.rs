//! SPEC-0213, criterion 7: any bytes as a certificate, a signature or a signature file.

#![no_main]

use chart_compiler::s100::catalogue::read_standalone;
use chart_compiler::s100::signature::{Signers, base64, installed};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    let root = installed(bytes);
    if let Ok(text) = std::str::from_utf8(bytes) {
        let _ = base64(text);
    }
    if let Ok(found) = read_standalone(bytes) {
        let signers = Signers::new(root.as_ref(), &found.certificates, 0);
        let _ = signers.judge(Some(&found.signature)).check.passes(bytes);
    }
});
