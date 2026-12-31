//! Variants of the encodings, dates, grids and framing (SPEC-0219).

use super::super::decode::{
    ccsds_holds, groups_hold, jpeg2000_holds, png_holds, simple_holds, spatial_holds,
};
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
/// before it reaches the decoder.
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

/// SPEC-0219, criteria 8 and 9: the parameters of CCSDS.
#[test]
fn ccsds_parameters_are_those_the_unpacking_takes() {
    // Section 5 with this many bits, flags, block size and reference sample interval.
    let five = |bits: u8, flags: u8, block: u8, interval: u16| {
        let mut five = vec![0; 19];
        five.extend([bits, 0, flags, block]);
        five.extend(interval.to_be_bytes());
        five
    };
    let data = [1];
    for good in [
        five(16, 4, 8, 1),
        five(16, 0x0E, 16, 128),
        five(8, 0, 32, 4096),
        five(20, 6, 64, 128),
        five(24, 6, 8, 128),
        five(32, 4, 8, 128),
    ] {
        assert!(ccsds_holds(&good, &data), "{good:?}");
    }
    assert!(ccsds_holds(&five(0, 0, 8, 1), &[]));
    for bad in [
        five(16, 0, 8, 128),
        five(9, 2, 8, 128),
        five(17, 4, 8, 128),
        five(24, 4, 8, 128),
        five(33, 4, 8, 128),
        five(16, 4, 12, 128),
        five(16, 4, 8, 0),
        five(16, 4, 8, 4097),
    ] {
        assert!(!ccsds_holds(&bad, &data), "{bad:?}");
    }
    assert!(!ccsds_holds(&five(16, 4, 8, 128), &[]));
    assert!(!ccsds_holds(&five(16, 4, 8, 128)[..24], &data));
}

/// A plain JPEG 2000 stream of 3 by 2 samples with these changes; only the headers matter.
fn stream(changes: &[(usize, u8)]) -> Vec<u8> {
    let mut stream = vec![0xFF, 0x4F, 0xFF, 0x51, 0, 41, 0, 0];
    // The image, its origin, the tile and its origin.
    for size in [3_u32, 2, 0, 0, 3, 2, 0, 0] {
        stream.extend(size.to_be_bytes());
    }
    stream.extend([0, 1, 15, 1, 1]);
    // At 45: COD, at 59: SOT, at 71: a comment in the tile header, at 77: SOD.
    stream.extend([0xFF, 0x52, 0, 12, 0, 0, 0, 1, 0, 0, 3, 3, 0, 1]);
    stream.extend([0xFF, 0x90, 0, 10, 0, 0, 0, 0, 0, 0, 0, 1]);
    stream.extend([0xFF, 0x64, 0, 4, 0, 0]);
    stream.extend([0xFF, 0x93, 0, 0xFF, 0xD9]);
    for &(at, byte) in changes {
        stream[at] = byte;
    }
    stream
}

/// SPEC-0219, criterion 9: each thing the headers of a JPEG 2000 stream must say.
#[test]
fn a_jpeg_2000_header_is_checked_item_by_item() {
    assert!(jpeg2000_holds(&stream(&[]), 6));
    assert!(!jpeg2000_holds(&stream(&[]), 5));
    // The length of the tile part, from its start to the end of the stream less the end marker.
    assert!(jpeg2000_holds(&stream(&[(68, 21)]), 6));
    assert!(!jpeg2000_holds(&stream(&[(68, 20)]), 6));
    let bad = [
        (1, 0x4E),
        (3, 0x50),
        (5, 40),
        (41, 2),
        (27, 2),
        (31, 1),
        (43, 2),
        (44, 2),
        (46, 0x53),
        (48, 1),
        (49, 1),
        (52, 2),
        (55, 2),
        (56, 2),
        (62, 9),
        (64, 1),
        (69, 1),
        (70, 2),
        (72, 0x5F),
        (74, 1),
        (78, 0x92),
        (80, 0),
        (81, 0),
    ];
    for (at, byte) in bad {
        assert!(!jpeg2000_holds(&stream(&[(at, byte)]), 6), "octet {at}");
    }
    for end in 0..81 {
        assert!(!jpeg2000_holds(&stream(&[])[..end], 6), "cut at {end}");
    }
}

/// SPEC-0219, criteria 8 and 9: each thing the header of a PNG image must say.
#[test]
fn a_png_header_is_checked_item_by_item() {
    let image = |depth: u8, colour: u8| {
        let mut image = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        image.extend([0, 0, 0, 3, 0, 0, 0, 2, depth, colour]);
        image
    };
    for (depth, colour, bits) in [(8, 0, 8), (16, 0, 16), (8, 2, 24), (8, 6, 32)] {
        assert!(png_holds(&image(depth, colour), 6, bits));
        assert!(!png_holds(&image(depth, colour), 5, bits));
        assert!(!png_holds(&image(depth, colour), 6, bits + 1));
    }
    assert!(!png_holds(&image(16, 2), 6, 16));
    for at in [0, 12] {
        let mut bad = image(8, 0);
        bad[at] ^= 1;
        assert!(!png_holds(&bad, 6, 8), "octet {at}");
    }
}

/// SPEC-0219, criteria 3 and 13: the bitmap of a constant field, past its first octet.
#[test]
fn a_constant_field_follows_every_octet_of_its_bitmap() {
    let message = no_groups(7.0, [0, 0]);
    let points = fields(&message)[0].values.len();
    let mut bitmap = vec![0; points.div_ceil(8)];
    bitmap[1] = 0x41;
    bitmap[2] = 0x80;
    let six = [vec![0, 0, 0, 0, 6, 0], bitmap].concat();
    let five = patch(&message, 5, 5, &3_u32.to_be_bytes());
    let changed = with_section(&five, six);
    let got = &fields(&changed)[0];
    // The file scans the grid in the same way whether it has a bitmap or not: the same values as
    // the crate's own packing with the same bitmap would give.
    let all = &fields(&message)[0];
    let columns = all.grid.columns;
    let northward = section(&message, 3)[71] & 0x40 != 0;
    let expected: Vec<usize> = [9, 15, 16]
        .iter()
        .map(|&at| {
            let (row, column) = (at / columns, at % columns);
            let row = if northward {
                row
            } else {
                all.grid.rows - 1 - row
            };
            row * columns + column
        })
        .collect();
    let kept: Vec<usize> = (0..points).filter(|&i| got.values[i].is_some()).collect();
    let mut expected = expected;
    expected.sort_unstable();
    assert_eq!(kept, expected);
}

/// SPEC-0219, criteria 8 and 13: only a field with neither groups nor data is taken as constant.
#[test]
fn a_field_of_no_groups_with_data_is_refused() {
    let message = no_groups(7.0, [0, 0]);
    let data = with_section(&message, vec![0, 0, 0, 0, 7, 1]);
    assert_eq!(refusal(&data), Some(Refusal::Malformed));
}

/// SPEC-0219, criterion 8: a message too short to hold anything is a bad length; one with room for
/// its end marker and no sections has no content.
#[test]
fn a_message_of_no_sections_is_refused() {
    let empty = assemble(0, &[]);
    assert_eq!(empty.len(), 20);
    assert_eq!(read(&empty).err(), Some(Refusal::Malformed));
    let mut short = empty[..19].to_vec();
    short[15] = 19;
    assert_eq!(read(&short).err(), Some(Refusal::BadLength));
}

/// SPEC-0219, criteria 8 and 9: what complex packing and spatial differencing trust.
#[test]
fn the_parameters_of_complex_packing_are_bounded() {
    let five = |bits: u8, groups: u32, order: u8, size: u8| {
        let mut five = vec![0; 49];
        five[19] = bits;
        five[31..35].copy_from_slice(&groups.to_be_bytes());
        five[47] = order;
        five[48] = size;
        five
    };
    assert!(groups_hold(&five(31, 9, 0, 0), 9));
    assert!(!groups_hold(&five(32, 9, 0, 0), 9));
    assert!(!groups_hold(&five(31, 10, 0, 0), 9));
    assert!(!groups_hold(&[0; 20], 9));

    assert!(spatial_holds(&five(31, 9, 1, 4), &[0; 8], 9));
    assert!(!spatial_holds(&five(31, 9, 1, 4), &[0; 7], 9));
    assert!(spatial_holds(&five(31, 9, 2, 3), &[0; 9], 9));
    assert!(!spatial_holds(&five(31, 9, 2, 3), &[0; 8], 9));
    for bad in [
        five(32, 9, 1, 1),
        five(31, 10, 1, 1),
        five(31, 9, 0, 1),
        five(31, 9, 3, 1),
        five(31, 9, 1, 5),
    ] {
        assert!(!spatial_holds(&bad, &[0; 64], 9));
    }
    assert!(!spatial_holds(&[0; 40], &[0; 64], 9));
}

/// SPEC-0219, criteria 8 and 9: simple packing has data for every value.
#[test]
fn simple_packing_needs_its_data() {
    assert!(simple_holds(12, &[0; 3], 2));
    assert!(!simple_holds(12, &[0; 2], 2));
    assert!(!simple_holds(33, &[0; 64], 2));
}
