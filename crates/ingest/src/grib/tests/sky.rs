//! SPEC-0304: cloud cover and precipitation, against what ecCodes reads.

use super::super::{Quantity, Skip, Statistic};
use super::support::*;

/// SPEC-0304, criteria 1 and 2: GFS gives percent, a rate and a total.
#[test]
fn gfs_cloud_and_precipitation_are_those_eccodes_reads() {
    assert_file("sky-gfs");
    let got = fields(&file("sky-gfs.grib2"));
    let quantities: Vec<_> = got.iter().map(|f| (f.quantity, f.statistic)).collect();
    assert_eq!(
        quantities,
        [
            (Quantity::CloudCover, None),
            (Quantity::PrecipitationRate, None),
            (Quantity::Precipitation, Some(Statistic::Accumulation)),
        ]
    );
}

/// SPEC-0304, criteria 1 and 2: IFS gives its cloud as a part, by a number of its own.
#[test]
fn ifs_cloud_and_precipitation_are_those_eccodes_reads() {
    assert_file("sky-ecmwf");
    let cloud = &fields(&file("sky-ecmwf.grib2"))[0];
    assert!(cloud.values.iter().flatten().any(|&v| v > 0.5));
}

/// SPEC-0304, criteria 1 and 2: AIFS gives percent and the total since the run.
#[test]
fn aifs_cloud_and_precipitation_are_those_eccodes_reads() {
    assert_file("sky-aifs");
}

/// SPEC-0304, criterion 1: a value just outside what a part of the sky can be.
#[test]
fn cloud_outside_zero_to_one_is_brought_inside() {
    // The first message is the cloud; a reference value of a thousand percent.
    let cloud = message("sky-gfs", 0);
    for (reference, want) in [(1_000.0_f32, 1.0), (-1_000.0, 0.0)] {
        let changed = patch(&cloud, 5, 11, &reference.to_be_bytes());
        let got = &fields(&changed)[0];
        assert!(got.values.iter().flatten().all(|&v| v == want), "{got:?}");
    }
}

/// SPEC-0304, criterion 2: rain is never less than none.
#[test]
fn rain_below_zero_is_none() {
    for index in [1, 2] {
        let changed = patch(
            &message("sky-gfs", index),
            5,
            11,
            &(-1.0e6_f32).to_be_bytes(),
        );
        let got = &fields(&changed)[0];
        assert!(got.values.iter().flatten().all(|&v| v == 0.0), "{got:?}");
    }
}

/// SPEC-0304, criterion 3: means over an interval and a layer of cloud.
#[test]
fn means_and_layers_are_skipped_and_counted() {
    assert_skipped(
        &file("sky-not-read.grib2"),
        // The low cloud is a parameter of its own.
        &[(Skip::Product, 2), (Skip::Quantity, 1)],
    );
    // Total cloud of a layer.
    assert_skipped(
        &patch(&message("sky-gfs", 0), 4, 22, &[214]),
        &[(Skip::Level, 1)],
    );
}

/// SPEC-0304, criterion 3: a total at one time, or a mean of one, is no total.
#[test]
fn a_total_that_is_not_accumulated_is_skipped() {
    let total = message("sky-gfs", 2);
    // The statistic of template 4.8, as a mean.
    assert_skipped(&patch(&total, 4, 46, &[0]), &[(Skip::Product, 1)]);
    // Template 4.0, at one time, with the parameter of a total.
    let rate = message("sky-gfs", 1);
    assert_skipped(&patch(&rate, 4, 10, &[8]), &[(Skip::Product, 1)]);
}

/// SPEC-0304, criterion 3: a pressure that says it is a total is none.
#[test]
fn another_quantity_accumulated_is_skipped() {
    let total = message("sky-gfs", 2);
    let pressure = patch(&patch(&total, 4, 9, &[3, 0]), 4, 22, &[101]);
    assert_skipped(&pressure, &[(Skip::Product, 1)]);
}
