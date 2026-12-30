//! SPEC-0208, criterion 9.

use std::io::Write;

use flate2::Compression;
use flate2::write::DeflateEncoder;

use super::*;

/// A ZIP archive of one file of the name, deflated or stored.
pub(crate) fn zipped(name: &str, bytes: &[u8], method: u16) -> Vec<u8> {
    let data = if method == 8 {
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(bytes).unwrap();
        encoder.finish().unwrap()
    } else {
        bytes.to_vec()
    };
    let mut crc = flate2::Crc::new();
    crc.update(bytes);
    // Flags, method, time and date, checksum, the two sizes, the name's and the extra's length.
    let mut common = Vec::new();
    for short in [0, method, 0, 0] {
        common.extend(short.to_le_bytes());
    }
    for long in [crc.sum(), data.len() as u32, bytes.len() as u32] {
        common.extend(long.to_le_bytes());
    }
    common.extend((name.len() as u16).to_le_bytes());
    common.extend(0_u16.to_le_bytes());
    let mut zip = b"PK\x03\x04\x14\0".to_vec();
    zip.extend(&common);
    zip.extend(name.as_bytes());
    zip.extend(&data);
    let directory = zip.len() as u32;
    zip.extend(b"PK\x01\x02\x14\0\x14\0");
    zip.extend(&common);
    // The comment's length, the disk, the attributes and where the file's own header is.
    zip.extend([0; 14]);
    zip.extend(name.as_bytes());
    let size = zip.len() as u32 - directory;
    zip.extend(b"PK\x05\x06\0\0\0\0\x01\0\x01\0");
    zip.extend(size.to_le_bytes());
    zip.extend(directory.to_le_bytes());
    zip.extend(0_u16.to_le_bytes());
    zip
}

fn text() -> Vec<u8> {
    b"the same words, the same words, the same words".to_vec()
}

#[test]
fn a_file_deflated_or_stored_unpacks() {
    for method in [0, 8] {
        let zip = zipped("101XX.000", &text(), method);
        assert_eq!(unpack(&zip, 1000), Some(text()), "{method}");
        // To the byte.
        assert_eq!(unpack(&zip, text().len()), Some(text()));
        assert_eq!(unpack(&zip, text().len() - 1), None);
    }
    let mut commented = zipped("a", &text(), 8);
    let end = commented.len() - 2;
    commented[end] = 5;
    commented.extend(b"hello");
    assert_eq!(unpack(&commented, 1000), Some(text()));
}

#[test]
fn what_is_not_one_sound_file_does_not_unpack() {
    let good = zipped("a", &text(), 8);
    let directory = good.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
    let end = good.len() - 22;
    let patched = |at: usize, value: u8| {
        let mut zip = good.clone();
        zip[at] = value;
        zip
    };
    for (what, bad) in [
        ("empty", Vec::new()),
        ("no archive", text()),
        ("two files", patched(end + 10, 2)),
        ("encrypted", patched(directory + 8, 1)),
        ("another method", patched(directory + 10, 12)),
        (
            "wrong checksum",
            patched(directory + 16, good[directory + 16] ^ 1),
        ),
        ("a size that lies", patched(directory + 24, 3)),
        ("a directory beyond the end", patched(end + 17, 0xff)),
        ("a file beyond the end", patched(directory + 43, 0xff)),
        ("data longer than there is", patched(directory + 21, 0xff)),
    ] {
        assert_eq!(unpack(&bad, 1000), None, "{what}");
    }
    for cut in 0..good.len() {
        assert_eq!(unpack(&good[..cut], 1000), None, "{cut}");
    }
}

#[test]
fn what_stands_around_the_file_is_passed_over() {
    // An extra field before the data, as archivers write one.
    let mut zip = zipped("a", &text(), 8);
    zip[28] = 4;
    zip.splice(31..31, [1, 2, 3, 4]);
    let end = zip.len() - 22;
    zip[end + 16] += 4;
    assert_eq!(unpack(&zip, 1000), Some(text()));
    // A comment that looks like an end of its own, of a length that it does not have.
    let mut zip = zipped("a", &text(), 8);
    let end = zip.len() - 22;
    zip[end + 20] = 23;
    zip.extend(b"PK\x05\x06");
    zip.extend([0; 19]);
    assert_eq!(unpack(&zip, 1000), Some(text()));
}
