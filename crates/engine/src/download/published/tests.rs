//! SPEC-0292, criterion 6.

use proptest::prelude::*;

use super::*;

#[test]
fn a_line_of_sha256sum_is_read() {
    let hash = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, b"held");
    let said = line(b"held", "a file");
    assert_eq!(
        hash_in(&said).as_ref().map(|hash| &hash[..]),
        Some(hash.as_ref())
    );
    // The name is not needed, and capitals are the same digits.
    let digits = said[..64].to_ascii_uppercase();
    assert_eq!(hash_in(&digits), hash_in(&said));
}

#[test]
fn what_is_not_a_sha256_is_refused() {
    let said = line(b"held", "a file");
    for bad in [
        &b""[..],
        b"<html>sign in</html>",
        &said[..63],
        &[&said[..64], b"0"].concat(),
        &[b"g", &said[1..]].concat(),
        &[b" ", &said[..]].concat(),
    ] {
        assert_eq!(hash_in(bad), None, "{}", String::from_utf8_lossy(bad));
    }
    let long = [&said[..], &vec![b' '; 1024]].concat();
    assert_eq!(hash_in(&long), None);
}

proptest! {
    #[test]
    fn any_bytes_do_not_panic(bytes in proptest::collection::vec(any::<u8>(), 0..1100)) {
        let _ = hash_in(&bytes);
    }
}
