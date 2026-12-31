//! SPEC-0208, criteria 9 and 11.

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

/// `text` as Info-ZIP writes it with `zip -fz`, from a file: the size is in the extra field and the
/// directory's place in the ZIP64 end record.
#[rustfmt::skip]
const FORCED: &[u8] = &[
    0x50, 0x4b, 0x03, 0x04, 0x2d, 0x00, 0x00, 0x00, 0x08, 0x00, 0xae, 0x71, 0x9e, 0x5d, 0x2b, 0x53,
    0x61, 0xcc, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01, 0x00, 0x30, 0x00, 0x61, 0x55,
    0x54, 0x09, 0x00, 0x03, 0x88, 0x11, 0x35, 0x6b, 0x88, 0x11, 0x35, 0x6b, 0x75, 0x78, 0x0b, 0x00,
    0x01, 0x04, 0x00, 0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x10, 0x00, 0x2e,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x15, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x2b,
    0xc9, 0x48, 0x55, 0x28, 0x4e, 0xcc, 0x4d, 0x55, 0x28, 0xcf, 0x2f, 0x4a, 0x29, 0xd6, 0x51, 0x28,
    0xc1, 0xcb, 0x07, 0x00, 0x50, 0x4b, 0x01, 0x02, 0x1e, 0x03, 0x2d, 0x00, 0x00, 0x00, 0x08, 0x00,
    0xae, 0x71, 0x9e, 0x5d, 0x2b, 0x53, 0x61, 0xcc, 0x15, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff,
    0x01, 0x00, 0x24, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0xa4, 0x81, 0x00, 0x00,
    0x00, 0x00, 0x61, 0x55, 0x54, 0x05, 0x00, 0x03, 0x88, 0x11, 0x35, 0x6b, 0x75, 0x78, 0x0b, 0x00,
    0x01, 0x04, 0x00, 0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x08, 0x00, 0x2e,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x50, 0x4b, 0x06, 0x06, 0x2c, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x1e, 0x03, 0x2d, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x53,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x64, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x50,
    0x4b, 0x06, 0x07, 0x00, 0x00, 0x00, 0x00, 0xb7, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01,
    0x00, 0x00, 0x00, 0x50, 0x4b, 0x05, 0x06, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x53,
    0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0x00, 0x00,
];

/// The same from a pipe, as `zip -fz -q out.zip -` writes it.
#[rustfmt::skip]
const PIPED: &[u8] = &[
    0x50, 0x4b, 0x03, 0x04, 0x2d, 0x00, 0x00, 0x00, 0x08, 0x00, 0xae, 0x71, 0x9e, 0x5d, 0x2b, 0x53,
    0x61, 0xcc, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01, 0x00, 0x14, 0x00, 0x2d, 0x01,
    0x00, 0x10, 0x00, 0x2e, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x15, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x2b, 0xc9, 0x48, 0x55, 0x28, 0x4e, 0xcc, 0x4d, 0x55, 0x28, 0xcf, 0x2f, 0x4a,
    0x29, 0xd6, 0x51, 0x28, 0xc1, 0xcb, 0x07, 0x00, 0x50, 0x4b, 0x01, 0x02, 0x1e, 0x03, 0x2d, 0x00,
    0x00, 0x00, 0x08, 0x00, 0xae, 0x71, 0x9e, 0x5d, 0x2b, 0x53, 0x61, 0xcc, 0x15, 0x00, 0x00, 0x00,
    0xff, 0xff, 0xff, 0xff, 0x01, 0x00, 0x0c, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00,
    0x80, 0x11, 0x00, 0x00, 0x00, 0x00, 0x2d, 0x01, 0x00, 0x08, 0x00, 0x2e, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x50, 0x4b, 0x06, 0x06, 0x2c, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1e,
    0x03, 0x2d, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x3b, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x48, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x50, 0x4b, 0x06, 0x07, 0x00,
    0x00, 0x00, 0x00, 0x83, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x50,
    0x4b, 0x05, 0x06, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x3b, 0x00, 0x00, 0x00, 0xff,
    0xff, 0xff, 0xff, 0x00, 0x00,
];

/// Where `signature` first stands in `zip`.
fn at(zip: &[u8], signature: &[u8]) -> usize {
    zip.windows(4).position(|w| w == signature).unwrap()
}

/// A ZIP64 archive of one file in which every field that may be left to the ZIP64 form is.
fn saturated(bytes: &[u8]) -> Vec<u8> {
    let plain = zipped("a", bytes, 8);
    let directory = at(&plain, b"PK\x01\x02");
    let mut zip = plain[..directory].to_vec();
    let mut entry = plain[directory..plain.len() - 22].to_vec();
    let packed = u32::from_le_bytes(entry[20..24].try_into().unwrap());
    // The two sizes, the file's place, and the length of the extra field.
    for place in [20..24, 24..28, 42..46] {
        entry[place].fill(0xff);
    }
    entry[30] = 28;
    entry.extend([1, 0, 24, 0]);
    for long in [bytes.len() as u64, u64::from(packed), 0] {
        entry.extend(long.to_le_bytes());
    }
    let record = zip.len() + entry.len();
    zip.extend(&entry);
    zip.extend(b"PK\x06\x06");
    zip.extend(44_u64.to_le_bytes());
    zip.extend([45, 0, 45, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    for long in [1, 1, entry.len() as u64, directory as u64] {
        zip.extend(long.to_le_bytes());
    }
    zip.extend(b"PK\x06\x07\0\0\0\0");
    zip.extend((record as u64).to_le_bytes());
    zip.extend(1_u32.to_le_bytes());
    zip.extend(b"PK\x05\x06\0\0\0\0");
    zip.extend([0xff; 12]);
    zip.extend([0, 0]);
    zip
}

#[test]
fn a_zip64_archive_unpacks() {
    for zip in [FORCED.to_vec(), PIPED.to_vec(), saturated(&text())] {
        assert_eq!(unpack(&zip, 1000), Some(text()));
        assert_eq!(unpack(&zip, text().len()), Some(text()));
        assert_eq!(unpack(&zip, text().len() - 1), None);
        for cut in 0..zip.len() {
            assert_eq!(unpack(&zip[..cut], 1000), None, "{cut}");
        }
    }
}

#[test]
fn a_zip64_archive_that_lacks_what_it_points_to_does_not_unpack() {
    let good = saturated(&text());
    let entry = at(&good, b"PK\x01\x02");
    let record = at(&good, b"PK\x06\x06");
    let locator = at(&good, b"PK\x06\x07");
    let extra = entry + 46 + 1;
    let patched = |at: usize, value: u8| {
        let mut zip = good.clone();
        zip[at] = value;
        zip
    };
    for (what, bad) in [
        ("no locator", patched(locator, 0)),
        ("no record", patched(record, 0)),
        ("a record beyond the end", patched(locator + 15, 0xff)),
        ("two files", patched(record + 32, 2)),
        ("a directory beyond the end", patched(record + 55, 0xff)),
        ("no extra field", patched(extra, 9)),
        ("an extra field cut short", patched(extra + 2, 16)),
        (
            "an extra field longer than there is",
            patched(extra + 2, 200),
        ),
        ("a size beyond any file", patched(extra + 11, 0xff)),
        ("data longer than there is", patched(extra + 19, 0xff)),
        ("a file beyond the end", patched(extra + 27, 0xff)),
    ] {
        assert_eq!(unpack(&bad, 1000), None, "{what}");
    }
}

/// A ZIP archive of files, stored.
fn many(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut content = Vec::new();
    let mut directory = Vec::new();
    for (name, bytes) in files {
        let one = zipped(name, bytes, 0);
        let at = one.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
        let mut entry = one[at..one.len() - 22].to_vec();
        entry[42..46].copy_from_slice(&(content.len() as u32).to_le_bytes());
        directory.extend(entry);
        content.extend(&one[..at]);
    }
    let count = (files.len() as u16).to_le_bytes();
    let offset = (content.len() as u32).to_le_bytes();
    let size = (directory.len() as u32).to_le_bytes();
    content.extend(directory);
    content.extend(b"PK\x05\x06\0\0\0\0");
    content.extend(count);
    content.extend(count);
    content.extend(size);
    content.extend(offset);
    content.extend([0, 0]);
    content
}

fn listed(zip: &[u8], most: Limits) -> Result<Vec<(String, Vec<u8>)>, Refused> {
    let mut got = Vec::new();
    each_file(&mut std::io::Cursor::new(zip), most, &mut |name, bytes| {
        got.push((name.to_owned(), bytes));
        Ok(())
    })?;
    Ok(got)
}

// SPEC-0269, criterion 2
#[test]
fn every_file_of_a_set_is_read() {
    let zip = many(&[
        ("ENC_ROOT/CATALOG.031", b"one"),
        ("ENC_ROOT/A/", b""),
        ("ENC_ROOT/A/b", b"two"),
    ]);
    let got = listed(&zip, LIMITS).expect("read");
    assert_eq!(
        got,
        [
            ("ENC_ROOT/CATALOG.031".to_owned(), b"one".to_vec()),
            ("ENC_ROOT/A/b".to_owned(), b"two".to_vec())
        ]
    );
}

// SPEC-0269, criterion 2
#[test]
fn a_set_that_could_do_harm_is_refused() {
    for name in ["../a", "a/../../b", "/etc/a", "a\\b", "c:a", ""] {
        let zip = many(&[(name, b"x")]);
        assert_eq!(listed(&zip, LIMITS), Err(Refused::Name), "{name}");
    }
    let zip = many(&[("a", b"12345"), ("b", b"12345")]);
    for most in [
        Limits { files: 1, ..LIMITS },
        Limits { file: 4, ..LIMITS },
        Limits { all: 9, ..LIMITS },
    ] {
        assert_eq!(listed(&zip, most), Err(Refused::TooLarge));
    }
    let mut damaged = zip.clone();
    damaged[31] ^= 1;
    assert_eq!(listed(&damaged, LIMITS), Err(Refused::Damaged));
    for cut in [0, 10, zip.len() - 1] {
        assert_eq!(listed(&zip[..cut], LIMITS), Err(Refused::Damaged));
    }
}
