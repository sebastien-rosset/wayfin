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
    for at in (0..content.len()).step_by(content.len() / 200) {
        let mut changed = content.clone();
        changed[at] ^= 0xff;
        let _ = ZoneFile::read(&packed(&changed));
        let _ = ZoneFile::read(&packed(&content[..at]));
    }
}

#[test]
fn outlines_of_more_points_than_a_map_has_are_refused() {
    // One zone with one area of one ring of 4 000 001 points at the origin, two bytes each.
    let mut content = b"TZFILE\x01\x00".to_vec();
    content.extend_from_slice(&[0; 8]);
    content.extend_from_slice(&[0; 6]); // Three empty texts.
    // One set of rules: the smallest TZif, of UTC.
    let mut block = b"TZif".to_vec();
    block.extend_from_slice(&[0; 32]);
    block.extend_from_slice(&[0, 0, 0, 1, 0, 0, 0, 4]);
    block.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    block.extend_from_slice(b"UTC\0");
    content.extend_from_slice(&1_u16.to_le_bytes());
    content.extend_from_slice(&u32::try_from(block.len()).expect("short").to_le_bytes());
    content.extend_from_slice(&block);
    content.extend_from_slice(&1_u16.to_le_bytes());
    content.extend_from_slice(&[1, 0, b'Z', 0, 0]);
    content.extend_from_slice(&1_u32.to_le_bytes());
    // One ring of 4 000 001 points.
    content.extend_from_slice(&[1, 0x81, 0x92, 0xf4, 0x01]);
    content.extend(std::iter::repeat_n(0, 8_000_002));
    assert_eq!(refused(&packed(&content)), ReadError::TooLarge);
}
