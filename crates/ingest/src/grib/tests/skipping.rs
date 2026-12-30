//! What is skipped and counted, and what is refused (SPEC-0219, criteria 6 and 7).

use super::super::{Quantity, Refusal, Skip, read};
use super::support::*;

/// A pressure message that is read as it is; the cases below change one thing in it.
fn pressure() -> Vec<u8> {
    message("gfs-atmos", 3)
}

/// The changed message is skipped for this reason, and the good field after it is read.
fn assert_skips(changed: &[u8], reason: Skip) {
    let bytes = [changed.to_vec(), pressure()].concat();
    let got = fields(&bytes);
    assert_eq!(got.len(), 1, "{reason:?}");
    assert_eq!(got[0].quantity, Quantity::Pressure);
    assert_skipped(&bytes, &[(reason, 1)]);
}

/// SPEC-0219, criterion 6.
#[test]
fn a_temperature_between_the_winds_is_skipped_and_counted() {
    assert_file("with-temperature");
    assert_skipped(&file("with-temperature.grib2"), &[(Skip::Quantity, 1)]);
}

/// SPEC-0219, criterion 6: the same category and number in another discipline is another quantity.
#[test]
fn a_quantity_of_another_discipline_is_skipped() {
    let mut other = pressure();
    other[6] = 2;
    assert_skips(&other, Skip::Quantity);
}

/// SPEC-0219, criterion 6 and the levels of the table.
#[test]
fn a_quantity_at_another_level_is_skipped() {
    // Category and number, level type, scale factor, scaled value.
    let cases: [(u8, u8, u8, u8, u32); 7] = [
        (2, 2, 103, 0, 100),
        (2, 3, 1, 0, 0),
        (2, 2, 103, 1, 10),
        (2, 22, 103, 0, 80),
        (3, 0, 1, 0, 0),
        (3, 1, 103, 0, 10),
        (2, 22, 101, 0, 0),
    ];
    for (category, number, level, scale, value) in cases {
        let changed = patch(&pressure(), 4, 9, &[category, number]);
        let changed = patch(&changed, 4, 22, &[level, scale]);
        let changed = patch(&changed, 4, 24, &value.to_be_bytes());
        assert_skips(&changed, Skip::Level);
    }
    // A wave height 10 m above ground.
    let changed = patch(&pressure(), 4, 9, &[0, 3]);
    let mut changed = patch(&changed, 4, 22, &[103, 0]);
    changed[6] = 10;
    assert_skips(&changed, Skip::Level);
}

/// SPEC-0219, criterion 6.
#[test]
fn a_lambert_grid_is_skipped() {
    let lambert = file("lambert.grib2");
    assert_eq!(fields(&lambert).len(), 0);
    assert_skipped(&lambert, &[(Skip::Grid, 1)]);
    assert_skips(&lambert, Skip::Grid);
}

/// SPEC-0219, criterion 6: template 3.40, a Gaussian grid.
#[test]
fn another_grid_template_is_skipped() {
    assert_skips(
        &patch(&pressure(), 3, 12, &40_u16.to_be_bytes()),
        Skip::Grid,
    );
}

/// SPEC-0219, criterion 6: templates 4.2 (derived from all members) and 4.5 (probability).
#[test]
fn another_product_template_is_skipped() {
    for template in [2_u16, 5] {
        let changed = patch(&pressure(), 4, 7, &template.to_be_bytes());
        assert_skips(&changed, Skip::Product);
    }
}

/// SPEC-0219, criterion 6: template 5.4, IEEE floating point, is not one of the packings.
#[test]
fn another_packing_is_skipped() {
    let changed = patch(&pressure(), 5, 9, &4_u16.to_be_bytes());
    assert_skips(&changed, Skip::Product);
}

/// SPEC-0219, criterion 6: each reason appears once, with its count.
#[test]
fn the_report_counts_each_reason() {
    let temperature = message("with-temperature", 1);
    let lambert = file("lambert.grib2");
    let lone = file("lone-u.grib2");
    let bytes = [temperature.clone(), lambert, pressure(), temperature, lone].concat();
    assert_eq!(fields(&bytes).len(), 1);
    assert_skipped(
        &bytes,
        &[
            (Skip::Quantity, 2),
            (Skip::Grid, 1),
            (Skip::LoneWindComponent, 1),
        ],
    );
}

/// SPEC-0219, criterion 7.
#[test]
fn an_edition_1_file_is_refused_as_edition_1() {
    assert_eq!(read(&file("edition1.grib")).err(), Some(Refusal::Edition1));
}

/// SPEC-0219, criterion 7.
#[test]
fn a_file_that_is_not_grib_is_refused_as_not_grib() {
    let mut no_magic = file("gfs-atmos.grib2");
    no_magic[0] = b'X';
    let inputs: [&[u8]; 5] = [
        b"",
        b"<html><body>404</body></html>",
        &[0; 64],
        b"BZh91AY&SY not decompressed",
        &no_magic,
    ];
    for bytes in inputs {
        assert_eq!(read(bytes).err(), Some(Refusal::NotGrib), "{bytes:?}");
    }
    // The reason tells the two apart.
    assert_eq!(refusal(&file("edition1.grib")), Some(Refusal::Edition1));
}
