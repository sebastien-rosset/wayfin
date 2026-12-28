//! SPEC-0187, criterion 8: any bytes as a stored shape, record or quality.

#![no_main]

use chart::pieces::{decode, encode};
use chart::record;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    if let Some(shape) = decode(bytes) {
        // Depths are compared as bytes, as they may be no numbers.
        let again = decode(&encode(&shape)).map(|s| encode(&s));
        assert_eq!(again, Some(encode(&shape)));
    }
    if let Some(one) = record::decode(bytes) {
        let encoded = record::encode(&one);
        assert_eq!(
            record::decode(&encoded).map(|r| record::encode(&r)),
            Some(encoded)
        );
    }
    let _ = record::decode_quality(bytes);
});
