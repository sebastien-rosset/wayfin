//! SPEC-0311, criterion 10: the base64 of the credential service (RFC 4648 section 10).

use super::base64::{decode, encode};

#[test]
fn the_standard_examples_are_written_and_read() {
    for (bytes, text) in [
        ("", ""),
        ("f", "Zg=="),
        ("fo", "Zm8="),
        ("foo", "Zm9v"),
        ("foob", "Zm9vYg=="),
        ("fooba", "Zm9vYmE="),
        ("foobar", "Zm9vYmFy"),
    ] {
        assert_eq!(encode(bytes.as_bytes()), text);
        assert_eq!(decode(text), Some(bytes.as_bytes().to_vec()));
    }
    for bad in ["Zg", "Zg=", "Z===", "Zm9v!", "====", "Zg==Zg=="] {
        assert_eq!(decode(bad), None, "{bad}");
    }
}
