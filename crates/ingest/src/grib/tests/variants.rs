//! Variants of the encodings, dates, grids and framing (SPEC-0219).

use super::super::{Refusal, Skip, Statistic, read};
use super::support::*;

/// A pressure field of the gust message's kind, one point for each value of a 13 by 13 grid.
fn complex() -> Vec<u8> {
    let message = message("packing-complex", 0);
    if section(&message, 4)[9..11] == [2, 2] {
        patch(&message, 4, 10, &[22])
    } else {
        message
    }
}

/// The message with one section replaced.
fn with_section(message: &[u8], new: Vec<u8>) -> Vec<u8> {
    let mut parts = sections(message);
    let old = parts.iter_mut().find(|s| s[4] == new[4]).unwrap();
    *old = new;
    assemble(message[6], &parts)
}

/// A constant field as NCEP's library writes it: no groups and no data.
fn no_groups(reference: f32, decimal: [u8; 2]) -> Vec<u8> {
    let message = complex();
    let mut five = section(&message, 5);
    five[11..15].copy_from_slice(&reference.to_be_bytes());
    five[15..17].copy_from_slice(&[0, 3]);
    five[17..19].copy_from_slice(&decimal);
    five[19] = 0;
    five[31..35].copy_from_slice(&[0; 4]);
    with_section(&with_section(&message, five), vec![0, 0, 0, 5, 7])
}

/// SPEC-0219, criteria 2 and 13: a constant field of no groups.
#[test]
fn a_complex_packed_field_of_no_groups_is_constant() {
    for (decimal, value) in [([0, 1], 25.0), ([0x80, 1], 2_500.0), ([0, 0], 250.0)] {
        let got = fields(&no_groups(250.0, decimal));
        assert_eq!(got[0].values, vec![Some(value); got[0].values.len()]);
    }
    // Directions are in degrees in the file.
    let mut direction = no_groups(180.0, [0, 0]);
    direction[6] = 10;
    let direction = patch(&direction, 4, 9, &[0, 10]);
    let direction = patch(&direction, 4, 22, &[1]);
    let got = fields(&direction);
    assert_eq!(got[0].values[0], Some(std::f32::consts::PI));
}

/// SPEC-0219, criteria 3 and 13: a constant field with a bitmap, and one with no value at all.
#[test]
fn a_bitmap_applies_to_a_field_of_no_groups() {
    let message = no_groups(7.0, [0, 0]);
    let points = fields(&message)[0].values.len();
    for (first, kept) in [(0x80_u8, 1), (0, 0)] {
        let mut bitmap = vec![0; points.div_ceil(8)];
        bitmap[0] = first;
        let six = [vec![0, 0, 0, 0, 6, 0], bitmap].concat();
        let five = patch(&message, 5, 5, &u32::to_be_bytes(kept));
        let got = fields(&with_section(&five, six));
        assert_eq!(got[0].values.iter().flatten().count(), kept as usize);
    }
}

/// SPEC-0219, criteria 6 and 11: what section 5 asks for that is not read is skipped, and the rest of
/// the file is read.
#[test]
fn an_unsupported_way_of_packing_is_skipped() {
    let spatial = message("gfs-atmos", 3);
    let cases = [
        // Values that are integers.
        patch(&complex(), 5, 20, &[1]),
        // Row by row group splitting.
        patch(&complex(), 5, 21, &[0]),
        // Missing value management that code table 5.5 does not have.
        patch(&complex(), 5, 22, &[3]),
        // Third order differencing.
        patch(&spatial, 5, 47, &[3]),
        patch(&spatial, 5, 47, &[0]),
        // Image samples of 12 bits.
        patch(&message("packing-png", 0), 5, 19, &[12]),
    ];
    for changed in cases {
        let changed = patch(&changed, 4, 9, &[3, 0]);
        let changed = patch(&changed, 4, 22, &[101]);
        let mut changed = changed;
        changed[6] = 0;
        let both = [changed, message("gfs-atmos", 3)].concat();
        assert_eq!(fields(&both).len(), 1);
        assert_skipped(&both, &[(Skip::Product, 1)]);
    }
}

/// The interval gust with another statistic (code table 4.10).
fn interval(statistic: u8) -> Vec<u8> {
    patch(&message("ecmwf-atmos", 3), 4, 46, &[statistic])
}

/// SPEC-0219, criteria 1, 11 and 12: what a value over an interval says of it.
#[test]
fn the_statistic_of_an_interval_is_kept() {
    for (code, statistic) in [
        (0, Statistic::Average),
        (2, Statistic::Maximum),
        (3, Statistic::Minimum),
    ] {
        assert_eq!(fields(&interval(code))[0].statistic, Some(statistic));
    }
    assert_eq!(fields(&message("gfs-atmos", 3))[0].statistic, None);
    // An accumulation is none of these quantities.
    assert_skipped(&interval(1), &[(Skip::Product, 1)]);
}

/// The PNG and CCSDS messages, as gusts.
fn packed(name: &str) -> Vec<u8> {
    let message = message(name, 0);
    if section(&message, 4)[9..11] == [2, 2] {
        patch(&message, 4, 10, &[22])
    } else {
        message
    }
}

/// SPEC-0219, criterion 8: an image whose samples are not what section 5 says, and unpacked
/// samples in another byte order than the one that is read, would give wrong values.
#[test]
fn samples_that_do_not_fit_section_5_are_refused() {
    let png = packed("packing-png");
    let bits = section(&png, 5)[19];
    assert!(matches!(bits, 8 | 16 | 24 | 32), "{bits}");
    let other = if bits == 8 { 16 } else { 8 };
    assert_eq!(
        refusal(&patch(&png, 5, 19, &[other])),
        Some(Refusal::Malformed)
    );

    let ccsds = packed("ecmwf-wave");
    let five = section(&ccsds, 5);
    assert!(five[19] > 8 && five[21] & 4 != 0, "{five:?}");
    let low_first = patch(&ccsds, 5, 21, &[five[21] & !4]);
    assert_eq!(refusal(&low_first), Some(Refusal::Malformed));
}

/// Where a marker segment of the JPEG 2000 stream starts in section 7.
fn marker(seven: &[u8], code: u8) -> usize {
    seven.windows(2).position(|w| w == [0xFF, code]).unwrap()
}

/// SPEC-0219, criterion 9: a JPEG 2000 stream that asks for more than GRIB2 files use is refused
/// before it reaches the decoder. Layers and precincts let a few hundred bytes take gigabytes.
#[test]
fn a_jpeg_2000_stream_with_layers_or_precincts_is_refused() {
    let jpeg = message("gfs-wave", 0);
    let seven = section(&jpeg, 7);
    let siz = marker(&seven, 0x51);
    let cod = marker(&seven, 0x52);
    let sot = marker(&seven, 0x90);
    let comment = marker(&seven, 0x64);
    let cases: [(&str, usize, &[u8]); 10] = [
        ("layers", cod + 6, &[0, 32]),
        ("precincts", cod + 4, &[1]),
        ("narrow code blocks", cod + 10, &[0]),
        ("low code blocks", cod + 11, &[0]),
        ("subsampled", siz + 41, &[2]),
        ("several tiles", siz + 22, &[0, 0, 0, 1]),
        ("a second tile part", sot + 11, &[2]),
        ("another tile", sot + 4, &[0, 1]),
        ("a longer tile part", sot + 6, &[0, 0, 0, 20]),
        ("another marker", comment + 1, &[0x5F]),
    ];
    for (what, at, bytes) in cases {
        let changed = patch(&jpeg, 7, at, bytes);
        assert_eq!(refusal(&changed), Some(Refusal::Malformed), "{what}");
    }
}

/// SPEC-0219, criterion 10: a bitmap defined once serves every field after it, and must cover the
/// grid of each.
#[test]
fn a_bitmap_is_counted_once_for_all_the_fields_that_use_it() {
    let message = pressure_on(
        grid_section(10, 1, (0, 0), (0, 9_000_000), (1_000_000, 0), 0x40),
        &[5],
    );
    let mut parts = sections(&message);
    parts[3][5..9].copy_from_slice(&1_u32.to_be_bytes());
    // The last six bits of the second octet are padding.
    parts[4] = vec![0, 0, 0, 0, 6, 0, 0, 0x7F];
    let mut again = parts[4].clone();
    again.truncate(6);
    again[5] = 254;
    let repeated = [
        parts[2].clone(),
        parts[3].clone(),
        again.clone(),
        parts[5].clone(),
    ];
    let mut all = parts.clone();
    all.extend(repeated.clone());
    let got = fields(&assemble(0, &all));
    assert_eq!(got.len(), 2);
    for field in got {
        let kept: Vec<bool> = field.values.iter().map(Option::is_some).collect();
        assert_eq!(
            kept,
            [
                false, false, false, false, false, false, false, false, false, true
            ]
        );
    }
    // The same bitmap on a grid of another size.
    let mut other = parts.clone();
    other.push(grid_section(
        2,
        1,
        (0, 0),
        (0, 1_000_000),
        (1_000_000, 0),
        0x40,
    ));
    other.extend(repeated);
    assert_eq!(
        read(&assemble(0, &other)).err(),
        Some(Refusal::BadPointCount)
    );
    // Nothing to repeat.
    let mut none = parts.clone();
    none[4] = again;
    assert_eq!(read(&assemble(0, &none)).err(), Some(Refusal::Malformed));
}

/// SPEC-0219, criterion 8: a bitmap of the wrong length.
#[test]
fn a_bitmap_that_does_not_cover_the_grid_is_refused() {
    let message = pressure_on(
        grid_section(10, 1, (0, 0), (0, 9_000_000), (1_000_000, 0), 0x40),
        &[5],
    );
    for bits in [vec![0x80], vec![0x80, 0, 0]] {
        let mut parts = sections(&message);
        parts[3][5..9].copy_from_slice(&1_u32.to_be_bytes());
        parts[4] = [vec![0, 0, 0, 0, 6, 0], bits].concat();
        assert_eq!(read(&assemble(0, &parts)).err(), Some(Refusal::BadLength));
    }
}

/// SPEC-0219, criteria 3 and 11: a field whose bitmap the centre defines elsewhere is not read.
#[test]
fn a_bitmap_defined_elsewhere_is_skipped() {
    let message = patch(&message("gfs-atmos", 3), 6, 5, &[1]);
    assert_skipped(&message, &[(Skip::Product, 1)]);
}

/// A reference time of section 1, and the Unix seconds it is.
fn at(year: u16, month: u8, day: u8, time: [u8; 3]) -> Vec<u8> {
    let mut bytes = year.to_be_bytes().to_vec();
    bytes.extend([month, day]);
    bytes.extend(time);
    patch(&message("gfs-atmos", 3), 1, 12, &bytes)
}

/// SPEC-0219, criterion 1: the reference time across leap days and centuries.
#[test]
fn reference_times_follow_the_gregorian_calendar() {
    let forecast = fields(&at(2026, 12, 29, [0, 0, 0]))[0].valid - 1_798_502_400;
    for (year, month, day, seconds) in [
        (2027, 1, 1, 1_798_761_600),
        (2027, 2, 28, 1_803_772_800),
        (2028, 2, 29, 1_835_395_200),
        (2028, 3, 1, 1_835_481_600),
        (2000, 3, 1, 951_868_800),
        (2100, 3, 1, 4_107_542_400),
        (1969, 12, 31, -86_400),
    ] {
        let got = fields(&at(year, month, day, [0, 0, 0]))[0].identity.run;
        assert_eq!(got, seconds, "{year}-{month}-{day}");
    }
    let late = fields(&at(2027, 1, 1, [23, 59, 60]))[0].identity.run;
    assert_eq!(late, 1_798_761_600 + 86_400);
    assert!(forecast > 0);
}

/// SPEC-0219, criterion 8: a date or a time that does not exist.
#[test]
fn an_impossible_reference_time_is_refused() {
    for bad in [
        at(2027, 0, 1, [0; 3]),
        at(2027, 13, 1, [0; 3]),
        at(2027, 1, 0, [0; 3]),
        at(2027, 1, 32, [0; 3]),
        at(2027, 1, 1, [24, 0, 0]),
        at(2027, 1, 1, [0, 60, 0]),
        at(2027, 1, 1, [0, 0, 61]),
    ] {
        assert_eq!(read(&bad).err(), Some(Refusal::Malformed));
    }
}

/// A grid of two rows and two columns around the equator, scanned north then east.
fn square() -> Vec<u8> {
    grid_section(
        2,
        2,
        (0, 0),
        (1_000_000, 1_000_000),
        (1_000_000, 1_000_000),
        0x40,
    )
}

/// SPEC-0219, criteria 6 and 11: grids with offset points, other angle units or rows of their own
/// lengths are not read.
#[test]
fn a_grid_that_is_not_plain_is_skipped() {
    let message = pressure_on(square(), &[1, 2, 3, 4]);
    assert_eq!(fields(&message).len(), 1);
    for (at, byte) in [(10, 2), (71, 0x41), (71, 0x48), (41, 1)] {
        assert_skipped(&patch(&message, 3, at, &[byte]), &[(Skip::Grid, 1)]);
    }
    let unset = patch(&message, 3, 38, &[0xFF; 4]);
    assert_eq!(fields(&unset).len(), 1);
}

/// SPEC-0219, criterion 8: positions off the globe, or ends against the scanning mode.
#[test]
fn a_grid_with_impossible_positions_is_refused() {
    for grid in [
        grid_section(
            2,
            2,
            (89_000_000, 0),
            (91_000_000, 1_000_000),
            (1_000_000, 0),
            0x40,
        ),
        grid_section(2, 2, (-91_000_000, 0), (0, 1_000_000), (1_000_000, 0), 0x40),
        grid_section(2, 2, (1_000_000, 0), (0, 1_000_000), (1_000_000, 0), 0x40),
        grid_section(2, 2, (0, 0), (1_000_000, 1_000_000), (1_000_000, 0), 0),
    ] {
        let message = pressure_on(grid, &[1, 2, 3, 4]);
        assert_eq!(read(&message).err(), Some(Refusal::Malformed));
    }
}

/// SPEC-0219, criterion 4: a single point has its increments, or none where they are not given.
#[test]
fn a_single_row_or_column_takes_its_step_from_the_increment() {
    for (increment, step) in [(250_000, 0.25), (u32::MAX, 0.0)] {
        let grid = grid_section(1, 1, (0, 0), (0, 0), (increment, increment), 0x40);
        let got = &fields(&pressure_on(grid, &[1]))[0];
        assert_eq!(got.grid.longitude_step.degrees(), step);
        assert_eq!(got.grid.latitude_step.degrees(), step);
    }
}

/// SPEC-0219, criterion 8: sections out of their order, and a message that stops before the data.
#[test]
fn sections_out_of_order_are_refused() {
    let parts = sections(&message("gfs-atmos", 3));
    let order = |numbers: &[usize]| {
        let chosen: Vec<_> = numbers.iter().map(|&n| parts[n].clone()).collect();
        read(&assemble(0, &chosen)).err()
    };
    assert_eq!(order(&[0, 1, 2, 3, 4, 5]), None);
    for bad in [
        &[0, 1, 2, 3, 4][..],
        &[0, 1, 2][..],
        &[1, 0, 2, 3, 4, 5][..],
        &[0, 0, 1, 2, 3, 4, 5][..],
        &[1, 2, 3, 4, 5][..],
        &[0, 1, 2, 3, 4, 5, 0][..],
    ] {
        assert_eq!(order(bad), Some(Refusal::Malformed), "{bad:?}");
    }
}
