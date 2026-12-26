//! SPEC-0155 criterion 12: any bytes are accepted or refused.

#![allow(clippy::expect_used)]

use std::io::Write;

use flate2::Compression;
use flate2::write::GzEncoder;
use timezones::{BUILT_IN, MOST_BYTES, MOST_UNPACKED, ReadError, ZoneFile};

fn packed(content: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(content).expect("packed");
    encoder.finish().expect("packed")
}

fn refused(bytes: &[u8]) -> ReadError {
    ZoneFile::read(bytes).expect_err("refused")
}

#[test]
fn what_is_not_a_whole_file_of_this_format_is_refused() {
    assert_eq!(refused(b""), ReadError::Damaged);
    assert_eq!(refused(b"hello"), ReadError::Damaged);
    assert_eq!(refused(&BUILT_IN[..BUILT_IN.len() / 2]), ReadError::Damaged);
    assert_eq!(refused(&packed(b"something else")), ReadError::Format);
    // Format 2.
    assert_eq!(
        refused(&packed(b"TZFILE\x02\x00\0\0\0\0\0\0\0\0")),
        ReadError::Format
    );
    // The header and no more.
    assert_eq!(
        refused(&packed(b"TZFILE\x01\x00\0\0\0\0\0\0\0\0")),
        ReadError::Content
    );
}

#[test]
fn a_file_over_a_limit_is_refused() {
    assert_eq!(refused(&vec![0; MOST_BYTES + 1]), ReadError::TooLarge);
    assert_eq!(
        refused(&packed(&vec![0; MOST_UNPACKED + 1])),
        ReadError::TooLarge
    );
}

#[test]
fn a_file_with_a_byte_changed_does_not_panic() {
    let mut content = Vec::new();
    std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(BUILT_IN), &mut content)
        .expect("unpacked");
    for at in (0..content.len()).step_by(content.len() / 20) {
        let mut changed = content.clone();
        changed[at] ^= 0xff;
        let _ = ZoneFile::read(&packed(&changed));
        let _ = ZoneFile::read(&packed(&content[..at]));
    }
}
