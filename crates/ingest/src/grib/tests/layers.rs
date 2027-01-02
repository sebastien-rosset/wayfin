//! SPEC-0355: cloud layers, precipitation type and visibility, against what ecCodes reads.

use super::super::{Quantity, Skip};
use super::support::*;

fn quantities(name: &str) -> Vec<Quantity> {
    let got = fields(&file(&format!("{name}.grib2")));
    got.iter().map(|field| field.quantity).collect()
}

/// SPEC-0355, criteria 1 and 2: GFS gives layers in percent, visibility and four flags.
#[test]
fn gfs_layers_visibility_and_flags_are_those_eccodes_reads() {
    assert_file("layers-gfs");
    assert_eq!(
        quantities("layers-gfs"),
        [
            Quantity::LowCloud,
            Quantity::MiddleCloud,
            Quantity::HighCloud,
            Quantity::Visibility,
            Quantity::RainFlag,
            Quantity::FreezingRainFlag,
            Quantity::IcePelletsFlag,
            Quantity::SnowFlag,
        ]
    );
}

/// SPEC-0355, criteria 1 and 2: IFS gives layers as parts, by numbers of its own, and a type.
#[test]
fn ifs_layers_and_type_are_those_eccodes_reads() {
    assert_file("layers-ecmwf");
    assert_eq!(quantities("layers-ecmwf")[3], Quantity::PrecipitationType);
}

/// SPEC-0355, criterion 1: AIFS gives its layers in percent.
#[test]
fn aifs_layers_are_those_eccodes_reads() {
    assert_file("layers-aifs");
}

/// A message whose every point holds `value`: simple packing of no bits.
fn constant(message: &[u8], value: f32) -> Vec<u8> {
    let points = section(message, 3)[6..10].to_vec();
    let mut five = vec![0, 0, 0, 0, 5];
    five.extend(points);
    five.extend([0, 0]);
    five.extend(value.to_be_bytes());
    five.extend([0, 0, 0, 0, 0, 0]);
    let changed: Vec<Vec<u8>> = sections(message)
        .into_iter()
        .map(|section| match section[4] {
            5 => five.clone(),
            7 => vec![0, 0, 0, 5, 7],
            _ => section,
        })
        .collect();
    assemble(message[6], &changed)
}

fn only_value(bytes: &[u8]) -> Option<f32> {
    let got = &fields(bytes)[0];
    assert!(got.values.windows(2).all(|pair| pair[0] == pair[1]));
    got.values[0]
}

/// SPEC-0355, criterion 2: every code of table 4.201 and what it is read as.
#[test]
fn precipitation_type_codes() {
    let message = message("layers-ecmwf", 3);
    for (codes, kind) in [
        (&[0][..], Some(0.0)),
        (&[1, 2, 11], Some(1.0)),
        (&[3, 12], Some(2.0)),
        (&[5, 6], Some(3.0)),
        (&[4, 7], Some(4.0)),
        (&[8, 9, 10], Some(5.0)),
        (&[13, 200, 255], None),
    ] {
        for &code in codes {
            let got = only_value(&constant(&message, f32::from(code as u8)));
            assert_eq!(got, kind, "code {code}");
        }
    }
}

/// SPEC-0355, criterion 2: DWD's significant weather (code 4677).
#[test]
fn significant_weather_codes() {
    // Centre 78 and category 19, number 25, on the IFS message's grid.
    let message = message("layers-ecmwf", 3);
    let message = patch(&patch(&message, 1, 5, &[0, 78]), 4, 9, &[19, 25]);
    for (codes, kind) in [
        (&[0, 3, 45, 48, 49][..], Some(0.0)),
        (&[50, 51, 55, 58, 61, 65, 80, 82, 95], Some(1.0)),
        (&[56, 57, 66, 67], Some(2.0)),
        (&[70, 71, 77, 78, 85, 86], Some(3.0)),
        (&[68, 69, 83, 84], Some(4.0)),
        (&[79, 87, 90, 96, 99], Some(5.0)),
        (&[100, 200], None),
    ] {
        for &code in codes {
            let got = only_value(&constant(&message, f32::from(code as u8)));
            assert_eq!(got, kind, "code {code}");
        }
    }
}

/// SPEC-0355, criteria 1 and 2: DWD's layers are one parameter, told apart by where they begin.
#[test]
fn dwd_layers_are_told_apart_by_their_first_surface() {
    let cloud = message("layers-aifs", 0);
    let cloud = patch(&patch(&cloud, 1, 5, &[0, 78]), 4, 9, &[6, 22]);
    for (pascals, quantity) in [
        (80_000_u32, Quantity::LowCloud),
        (40_000, Quantity::MiddleCloud),
        (0, Quantity::HighCloud),
    ] {
        let surface = patch(
            &patch(&cloud, 4, 22, &[100, 0]),
            4,
            24,
            &pascals.to_be_bytes(),
        );
        assert_eq!(fields(&surface)[0].quantity, quantity);
    }
    assert_skipped(
        &patch(
            &patch(&cloud, 4, 22, &[100, 0]),
            4,
            24,
            &50_000_u32.to_be_bytes(),
        ),
        &[(Skip::Level, 1)],
    );
}

/// SPEC-0355, criterion 1: visibility is never less than none.
#[test]
fn visibility_below_zero_is_none() {
    let got = only_value(&constant(&message("layers-gfs", 3), -5.0));
    assert_eq!(got, Some(0.0));
}

/// SPEC-0355, criterion 3: a mean of one, or another level, is not read.
#[test]
fn other_levels_and_statistics_are_skipped() {
    let layer = message("layers-gfs", 0);
    assert_skipped(&patch(&layer, 4, 22, &[103]), &[(Skip::Level, 1)]);
    let visibility = message("layers-gfs", 3);
    assert_skipped(&patch(&visibility, 4, 22, &[101]), &[(Skip::Level, 1)]);
    // The same over an interval: the mean of the total cloud file, renumbered to a flag.
    let mean = patch(&message("sky-not-read", 0), 4, 22, &[1]);
    for number in [[6, 3], [19, 0], [1, 192]] {
        assert_skipped(&patch(&mean, 4, 9, &number), &[(Skip::Product, 1)]);
    }
}
