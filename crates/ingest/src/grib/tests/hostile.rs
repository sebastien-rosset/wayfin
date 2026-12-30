//! Files that are refused, limits and bytes that must not panic (SPEC-0219, criteria 8 and 9).

use proptest::prelude::*;

use super::super::{Limits, MAX_FILE_BYTES, MAX_POINTS, Refusal, read, read_with};
use super::support::*;

/// `read` itself refuses the file, whichever of its messages is bad.
fn assert_refused(bytes: &[u8], reasons: &[Refusal], what: &str) {
    let got = read(bytes).err();
    assert!(
        got.is_some_and(|got| reasons.contains(&got)),
        "{what}: {got:?}, not one of {reasons:?}"
    );
}

/// Bad alone and bad after a good message: the whole file is refused either way.
fn assert_message_refused(bad: &[u8], reasons: &[Refusal], what: &str) {
    assert_refused(bad, reasons, what);
    let after = [message("gfs-atmos", 3), bad.to_vec()].concat();
    assert_refused(&after, reasons, what);
}

fn pressure() -> Vec<u8> {
    message("gfs-atmos", 3)
}

fn with_total(message: &[u8], total: u64) -> Vec<u8> {
    let mut message = message.to_vec();
    message[8..16].copy_from_slice(&total.to_be_bytes());
    message
}

/// SPEC-0219, criterion 8: every cut that is not between two messages.
#[test]
fn a_file_that_ends_early_is_refused() {
    let bytes = file("packing-simple.grib2");
    let boundary = messages(&bytes)[0].len();
    for end in 4..bytes.len() {
        if end == boundary {
            assert_eq!(read(&bytes[..end]).err(), None, "one whole message");
        } else {
            assert_refused(
                &bytes[..end],
                &[Refusal::Truncated],
                &format!("cut at {end}"),
            );
        }
    }
}

/// SPEC-0219, criterion 8.
#[test]
fn a_message_that_does_not_end_where_its_length_says_is_refused() {
    let good = pressure();
    let length = good.len() as u64;
    assert_message_refused(
        &with_total(&good, length - 1),
        &[Refusal::BadLength],
        "one byte short",
    );
    let longer = [with_total(&good, length + 1), good.clone()].concat();
    assert_refused(&longer, &[Refusal::BadLength], "one byte long");
    for total in [0, 4, 16, 20, length + 1, 1 << 32, u64::MAX] {
        assert_message_refused(
            &with_total(&good, total),
            &[Refusal::BadLength, Refusal::Truncated],
            &format!("total length {total}"),
        );
    }
    let mut unmarked = good.clone();
    let end = unmarked.len() - 1;
    unmarked[end] = b'8';
    assert_message_refused(&unmarked, &[Refusal::BadLength], "no end marker");
    let trailing = [good.clone(), b"junk".to_vec()].concat();
    assert_refused(
        &trailing,
        &[Refusal::BadLength, Refusal::NotGrib, Refusal::Truncated],
        "bytes after the last message",
    );
}

/// SPEC-0219, criterion 8, including a section that says it is 4 GB long.
#[test]
fn a_section_length_that_does_not_fit_the_message_is_refused() {
    let good = pressure();
    for number in [1, 3, 4, 5, 6, 7] {
        let length = section(&good, number).len() as u32;
        for wrong in [0, 1, 4, good.len() as u32, 0x7FFF_FFFF, u32::MAX] {
            assert_message_refused(
                &patch(&good, number, 0, &wrong.to_be_bytes()),
                &[Refusal::BadLength],
                &format!("section {number} of {length} bytes says {wrong}"),
            );
        }
        for wrong in [length - 1, length + 1] {
            assert_message_refused(
                &patch(&good, number, 0, &wrong.to_be_bytes()),
                &[Refusal::BadLength, Refusal::Malformed],
                &format!("section {number} of {length} bytes says {wrong}"),
            );
        }
    }
}

/// SPEC-0219, criterion 8: a count that is not the grid's.
#[test]
fn a_number_of_points_other_than_the_grid_is_refused() {
    let good = pressure();
    for (number, at) in [(3, 6), (5, 5)] {
        for count in [0_u32, 168, 170, u32::MAX] {
            assert_message_refused(
                &patch(&good, number, at, &count.to_be_bytes()),
                &[Refusal::BadPointCount],
                &format!("section {number} says {count} points"),
            );
        }
    }
    // With a bitmap, section 5 counts the points that have a value.
    let waves = message("gfs-wave", 0);
    assert_message_refused(
        &patch(&waves, 5, 5, &170_u32.to_be_bytes()),
        &[Refusal::BadPointCount],
        "more values than points",
    );
}

/// SPEC-0219, criterion 8: rows times columns is compared without overflow.
#[test]
fn a_grid_whose_rows_times_columns_overflows_is_refused() {
    for (columns, rows) in [
        (65_536_u32, 65_537_u32),
        (u32::MAX - 1, u32::MAX - 1),
        (0, 0),
    ] {
        let changed = patch(&pressure(), 3, 30, &columns.to_be_bytes());
        let changed = patch(&changed, 3, 34, &rows.to_be_bytes());
        assert_message_refused(
            &changed,
            &[Refusal::BadPointCount],
            &format!("{columns} columns, {rows} rows"),
        );
    }
}

/// SPEC-0219, criterion 8 and the table of limits.
#[test]
fn the_limit_of_points_is_6_500_000() {
    assert_eq!(MAX_POINTS, 6_500_000);
    assert_eq!(Limits::default().points, MAX_POINTS);
    let line = |points: u32| {
        let last = i64::from(points - 1) * 10;
        let grid = grid_section(points, 1, (0, 0), (0, last), (10, 10), 0);
        pressure_on(grid, &[])
    };
    let got = fields(&line(6_500_000));
    assert_eq!(got[0].values.len(), 6_500_000);
    assert_refused(
        &line(6_500_001),
        &[Refusal::BadPointCount],
        "over the limit",
    );
}

/// SPEC-0219, criteria 1 and 8: the grid the limit is set for, a global 0.1° one, is read.
#[test]
fn a_global_tenth_degree_grid_is_within_the_limits() {
    let grid = grid_section(
        3_600,
        1_801,
        (90_000_000, 0),
        (-90_000_000, 359_900_000),
        (100_000, 100_000),
        0,
    );
    let got = fields(&pressure_on(grid, &[]));
    assert_eq!((got[0].grid.columns, got[0].grid.rows), (3_600, 1_801));
}

/// SPEC-0219, criterion 8.
#[test]
fn a_field_over_a_smaller_limit_of_points_is_refused() {
    let good = pressure();
    let limits = |points| Limits {
        points,
        ..Limits::default()
    };
    assert_eq!(read_with(&good, limits(169)).err(), None);
    assert_eq!(
        read_with(&good, limits(168)).err(),
        Some(Refusal::BadPointCount)
    );
}

/// SPEC-0219, criterion 8 and the table of limits.
#[test]
fn a_file_over_the_size_limit_is_refused() {
    assert_eq!(MAX_FILE_BYTES, 1 << 30);
    assert_eq!(Limits::default().file_bytes, MAX_FILE_BYTES);
    let good = pressure();
    let limits = |file_bytes| Limits {
        file_bytes,
        ..Limits::default()
    };
    assert_eq!(read_with(&good, limits(good.len())).err(), None);
    assert_eq!(
        read_with(&good, limits(good.len() - 1)).err(),
        Some(Refusal::TooLarge)
    );
}

/// The CRC of a PNG chunk.
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
        }
    }
    !crc
}

/// A message of a test file that is decoded on its own: a wind component is made a gust, since one
/// without the other is not returned and so never decoded.
fn decodable(name: &str) -> Vec<u8> {
    let message = message(name, 0);
    if section(&message, 4)[9..11] == [2, 2] {
        patch(&message, 4, 10, &[22])
    } else {
        message
    }
}

/// SPEC-0219, criterion 9: an image inside a message cannot ask for more than the grid holds.
#[test]
fn an_image_that_claims_to_be_huge_is_refused() {
    let png = decodable("packing-png");
    let mut seven = section(&png, 7);
    // After the section header: the signature (8), then IHDR's length, name, width and height.
    seven[21..25].copy_from_slice(&1_000_000_u32.to_be_bytes());
    seven[25..29].copy_from_slice(&1_000_000_u32.to_be_bytes());
    let crc = crc32(&seven[17..34]);
    seven[34..38].copy_from_slice(&crc.to_be_bytes());
    let png = patch(&png, 7, 0, &seven);

    let jpeg = message("gfs-wave", 0);
    assert_eq!(section(&jpeg, 7)[5..9], [0xFF, 0x4F, 0xFF, 0x51]);
    // SIZ: marker, length, capabilities, then the width and height of the image.
    let jpeg = patch(&jpeg, 7, 13, &1_000_000_u32.to_be_bytes());
    let jpeg = patch(&jpeg, 7, 17, &1_000_000_u32.to_be_bytes());

    for (what, bytes) in [("PNG", png), ("JPEG 2000", jpeg)] {
        let got = refusal(&bytes);
        assert!(
            matches!(got, Some(Refusal::Malformed | Refusal::BadPointCount)),
            "{what}: {got:?}"
        );
    }
}

/// SPEC-0219, criterion 9: compressed data cut short inside a well framed message.
#[test]
fn data_that_is_too_short_for_its_points_is_refused() {
    for name in [
        "packing-simple",
        "packing-complex",
        "gfs-atmos",
        "gfs-wave",
        "ecmwf-wave",
        "packing-png",
    ] {
        let good = decodable(name);
        assert_eq!(refusal(&good), None, "{name}");
        let mut parts = sections(&good);
        let seven = parts.iter_mut().find(|s| s[4] == 7).unwrap();
        seven.truncate(5 + (seven.len() - 5) / 4);
        let got = refusal(&assemble(good[6], &parts));
        assert_eq!(got, Some(Refusal::Malformed), "{name}");
    }
}

/// SPEC-0219, criterion 9: widths and counts that no file can mean.
#[test]
fn absurd_packing_parameters_do_not_panic() {
    for name in ["packing-simple", "packing-complex", "gfs-atmos", "gfs-wave"] {
        let good = decodable(name);
        assert_eq!(fields(&good).len(), 1, "{name}");
        let length = section(&good, 5).len();
        for at in 11..length {
            for byte in [0, 0x7F, 0x80, 0xFF] {
                exercise(&patch(&good, 5, at, &[byte]));
            }
        }
    }
}

/// Reads and decodes whatever it is given; what is returned must hold together.
fn exercise(bytes: &[u8]) {
    // A small limit keeps a mutated count from costing the test run memory and time.
    let limits = Limits {
        points: 10_000,
        ..Limits::default()
    };
    let Ok(forecast) = read_with(bytes, limits) else {
        return;
    };
    let _ = forecast.skipped();
    for field in forecast.fields() {
        let Ok(field) = field else { break };
        let grid = field.grid;
        assert!(field.values.len() <= limits.points);
        assert_eq!(
            grid.rows.checked_mul(grid.columns),
            Some(field.values.len())
        );
        let _ = grid.position(0, 0);
        let _ = grid.position(grid.rows, grid.columns);
    }
}

/// The good files the mutations start from: one of each packing, grid and product.
const SEEDS: [&str; 10] = [
    "gfs-atmos",
    "gfs-wave",
    "ecmwf-atmos",
    "ecmwf-wave",
    "packing-simple",
    "packing-complex",
    "packing-png",
    "member",
    "scan-both",
    "lambert",
];

/// A seed that is read, so that a mutation starts from bytes that reach the decoder.
fn seed(index: usize) -> Vec<u8> {
    let bytes = file(&format!("{}.grib2", SEEDS[index]));
    assert!(read(&bytes).is_ok(), "{} is read", SEEDS[index]);
    bytes
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// SPEC-0219, criterion 9.
    #[test]
    fn changed_bytes_never_panic(
        index in 0..SEEDS.len(),
        edits in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..8),
    ) {
        let mut bytes = seed(index);
        for (at, byte) in edits {
            let at = at.index(bytes.len());
            bytes[at] = byte;
        }
        exercise(&bytes);
    }

    /// SPEC-0219, criterion 9: cut anywhere, with the total length made to agree or not.
    #[test]
    fn cut_bytes_never_panic(
        index in 0..SEEDS.len(),
        at in any::<prop::sample::Index>(),
        agree in any::<bool>(),
    ) {
        let mut bytes = seed(index);
        bytes.truncate(at.index(bytes.len()));
        if agree && bytes.len() >= 20 {
            let total = bytes.len() as u64;
            bytes[8..16].copy_from_slice(&total.to_be_bytes());
            let end = bytes.len() - 4;
            bytes[end..].copy_from_slice(b"7777");
        }
        exercise(&bytes);
    }

    /// SPEC-0219, criterion 9: a section or message length of any size, up to 4 GB and beyond.
    #[test]
    fn any_declared_length_never_panics(
        index in 0..SEEDS.len(),
        which in any::<prop::sample::Index>(),
        length in prop_oneof![Just(u32::MAX), Just(0xFFFF_FFF0), any::<u32>(), 0..64_u32],
    ) {
        let mut bytes = seed(index);
        // Section starts of the first message; 12 stands for the low half of its total length.
        let mut starts = vec![12];
        let mut at = 16;
        for section in sections(&messages(&bytes)[0]) {
            starts.push(at);
            at += section.len();
        }
        let start = starts[which.index(starts.len())];
        bytes[start..start + 4].copy_from_slice(&length.to_be_bytes());
        exercise(&bytes);
    }

    /// SPEC-0219, criterion 9: sections dropped, repeated or out of order, well framed.
    #[test]
    fn rearranged_sections_never_panic(
        index in 0..SEEDS.len(),
        picks in prop::collection::vec(any::<prop::sample::Index>(), 0..12),
    ) {
        let bytes = seed(index);
        let first = messages(&bytes)[0].clone();
        let parts = sections(&first);
        let picked: Vec<_> = picks.iter().map(|p| parts[p.index(parts.len())].clone()).collect();
        exercise(&assemble(first[6], &picked));
    }

    /// SPEC-0219, criterion 9.
    #[test]
    fn any_bytes_never_panic(tail in prop::collection::vec(any::<u8>(), 0..512)) {
        exercise(&tail);
        let mut bytes = b"GRIB\0\0\0\x02".to_vec();
        bytes.extend((16 + tail.len() as u64 + 4).to_be_bytes());
        bytes.extend(&tail);
        bytes.extend(b"7777");
        exercise(&bytes);
    }
}
