//! SPEC-0185: the records of a file and the catalogue (criteria 6, 7 and 9). Cells are in `cell`.

mod build;
mod cell;

use super::*;
use build::{FT, UT, catd, file, record};

fn damaged(record: Option<usize>, damage: Damage) -> Refusal {
    Refusal::Damaged { record, damage }
}

fn catalogue(entries: &[(&str, &str)]) -> Vec<u8> {
    let records = entries
        .iter()
        .enumerate()
        .map(|(index, (name, crc))| catd(index, name, crc))
        .collect::<Vec<_>>();
    file(&records)
}

#[test]
fn the_checksum_is_that_of_iso_3309() {
    assert_eq!(crc::crc32(b"123456789"), 0xCBF4_3926);
    assert_eq!(crc::crc32(b""), 0);
}

#[test]
fn a_catalogue_lists_its_files_and_checksums() {
    let bytes = catalogue(&[
        ("CATALOG.031", ""),
        ("XX5TEST1\\XX5TEST1.000", "85156347"),
        // Written without its leading zero, as NOAA does.
        ("XX5TEST2\\XX5TEST2.000", "86BCF1D"),
    ]);
    let entry = |file: &str, checksum| CatalogueEntry {
        file: file.into(),
        checksum,
    };
    assert_eq!(
        read_catalogue(&bytes),
        Ok(vec![
            entry("CATALOG.031", None),
            entry("XX5TEST1\\XX5TEST1.000", Some(0x8515_6347)),
            entry("XX5TEST2\\XX5TEST2.000", Some(0x086B_CF1D)),
        ])
    );
}

#[test]
fn a_damaged_catalogue_is_refused() {
    for crc in ["12345678A", "XYZ", "-1"] {
        assert_eq!(
            read_catalogue(&catalogue(&[("A.000", crc)])),
            Err(damaged(Some(1), Damage::Field)),
            "{crc}"
        );
    }
    let cut = record(
        b'D',
        &[
            ("0001", b"00001\x1e"),
            ("CATD", b"CD0000000001A.000\x1f\x1e"),
        ],
    );
    assert_eq!(
        read_catalogue(&file(&[cut])),
        Err(damaged(Some(1), Damage::Field))
    );
    let other = record(b'D', &[("0001", b"00001\x1e")]);
    assert_eq!(
        read_catalogue(&file(&[other])),
        Err(damaged(Some(1), Damage::MissingRecord))
    );
    assert_eq!(
        read_catalogue(&file(&[])),
        Err(damaged(None, Damage::MissingRecord))
    );
    assert_eq!(
        read_catalogue(b""),
        Err(damaged(None, Damage::MissingRecord))
    );
}

#[test]
fn a_record_that_does_not_fit_is_refused() {
    let good = catalogue(&[("A.000", "")]);
    assert!(read_catalogue(&good).is_ok());
    // Cut anywhere inside a record.
    let first = build::length_of_first(&good);
    for end in (1..good.len()).filter(|&end| end != first) {
        assert!(
            matches!(read_catalogue(&good[..end]), Err(Refusal::Damaged { .. })),
            "cut at {end}"
        );
    }
    // A leader that says nonsense.
    for (at, byte) in [
        (0, b'x'),
        (12, b'x'),
        (20, b'0'),
        (21, b'x'),
        (23, b'0'),
        (6, b'L'),
    ] {
        let mut bytes = good.clone();
        bytes[first + at] = byte;
        assert_eq!(
            read_catalogue(&bytes),
            Err(damaged(Some(1), Damage::Record)),
            "byte {at}"
        );
    }
}

#[test]
fn a_field_without_its_terminator_is_refused() {
    let bytes = file(&[record(b'D', &[("0001", b"00001")])]);
    assert_eq!(
        read_catalogue(&bytes),
        Err(damaged(Some(1), Damage::Record))
    );
}

#[test]
fn a_file_over_the_limit_is_refused() {
    let bytes = vec![b'0'; MAX_BYTES + 1];
    assert_eq!(read_catalogue(&bytes), Err(Refusal::TooLarge));
}

#[test]
fn fields_are_given_without_their_terminators() {
    let bytes = file(&[record(
        b'D',
        &[("0001", &[b'1', FT]), ("NATF", &[b'a', 0, UT, 0, FT, 0])],
    )]);
    let records = iso8211::records(&bytes).unwrap();
    let fields: Vec<_> = records[1].iter().map(|f| (f.tag, f.data)).collect();
    assert_eq!(
        fields,
        [
            (&b"0001"[..], &b"1"[..]),
            (&b"NATF"[..], &[b'a', 0, UT, 0][..])
        ]
    );
}
