//! What is read, against what ecCodes reads (SPEC-0219, criteria 1 to 5).

use super::super::{Field, Grid, Quantity, Skip, heading, read};
use super::support::*;

/// The data representation template number of each message of a file.
fn packings(name: &str) -> Vec<u16> {
    messages(&file(&format!("{name}.grib2")))
        .iter()
        .map(|m| {
            let s = section(m, 5);
            u16::from_be_bytes([s[9], s[10]])
        })
        .collect()
}

/// SPEC-0219, criteria 1 and 3.
#[test]
fn gfs_atmosphere_fields_are_those_eccodes_reads() {
    assert_file("gfs-atmos");
}

/// SPEC-0219, criteria 1 and 3.
#[test]
fn gfs_wave_fields_are_those_eccodes_reads() {
    assert_file("gfs-wave");
}

/// SPEC-0219, criteria 1 and 3. The gust covers the interval from hour 23 to hour 24.
#[test]
fn ecmwf_atmosphere_fields_are_those_eccodes_reads() {
    assert_file("ecmwf-atmos");
}

/// SPEC-0219, criteria 1 and 3.
#[test]
fn ecmwf_wave_fields_are_those_eccodes_reads() {
    assert_file("ecmwf-wave");
}

/// SPEC-0219, criterion 1: the member of an ensemble is part of the identity.
#[test]
fn an_ensemble_member_is_kept() {
    assert_file("member");
    let got = fields(&file("member.grib2"));
    assert!(got.iter().all(|f| f.identity.member == Some(3)));
}

/// SPEC-0219, criterion 1: template 4.11, a member over an interval.
#[test]
fn an_ensemble_member_over_an_interval_has_both() {
    let gust = message("ecmwf-atmos", 3);
    let mut parts = sections(&gust);
    let four = parts.iter_mut().find(|s| s[4] == 4).unwrap();
    four[7..9].copy_from_slice(&11_u16.to_be_bytes());
    // Ensemble type, perturbation number and number of members, after the 4.0 part.
    four.splice(34..34, [1, 7, 50]);
    let got = fields(&assemble(0, &parts));
    let plain = &fields(&gust)[0];
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].identity.member, Some(7));
    assert_eq!(got[0].valid, plain.valid);
    assert_eq!(got[0].interval_start, plain.interval_start);
    assert_eq!(got[0].interval_start, Some(got[0].valid - 3_600));
}

/// SPEC-0219, criterion 1: the forecast time is in the unit the file says.
#[test]
fn the_valid_time_follows_the_unit_of_the_forecast_time() {
    let pressure = message("gfs-atmos", 3);
    let run = unix(20_261_229, 0);
    // Code table 4.4: minute, hour, day, 3 hours, 6 hours, 12 hours, second.
    for (unit, seconds) in [
        (0_u8, 60_i64),
        (1, 3_600),
        (2, 86_400),
        (10, 10_800),
        (11, 21_600),
        (12, 43_200),
        (13, 1),
    ] {
        let changed = patch(
            &patch(&pressure, 4, 17, &[unit]),
            4,
            18,
            &5_u32.to_be_bytes(),
        );
        assert_eq!(fields(&changed)[0].valid, run + 5 * seconds, "unit {unit}");
    }
}

/// SPEC-0219, criteria 1 and the table of quantities: each code is its own quantity, at each level
/// the table allows.
#[test]
fn each_quantity_of_the_table_is_read_at_its_levels() {
    use Quantity::*;
    let base = message("gfs-atmos", 3);
    // Discipline, category, number, level type, scale, scaled value.
    let cases = [
        (0, 2, 22, 1, 0, 0, Gust),
        (0, 2, 22, 103, 0, 10, Gust),
        (0, 2, 22, 103, 1, 100, Gust),
        (0, 3, 0, 101, 0, 0, Pressure),
        (0, 3, 1, 101, 0, 0, Pressure),
        (10, 0, 3, 1, 0, 1, WaveHeight),
        (10, 0, 3, 101, 0, 0, WaveHeight),
        (10, 0, 10, 1, 0, 1, PrimaryWaveDirection),
        (10, 0, 14, 101, 0, 0, MeanWaveDirection),
        (10, 0, 11, 1, 0, 1, PrimaryWavePeriod),
        (10, 0, 15, 101, 0, 0, MeanWavePeriod),
        (10, 0, 34, 1, 0, 1, PeakWavePeriod),
    ];
    for (discipline, category, number, level, scale, value, quantity) in cases {
        let mut changed = patch(&base, 4, 9, &[category, number]);
        changed = patch(&changed, 4, 22, &[level, scale]);
        changed = patch(&changed, 4, 24, &u32::to_be_bytes(value));
        changed[6] = discipline;
        let got = fields(&changed);
        assert_eq!(got.len(), 1, "{quantity:?} at level {level}");
        assert_eq!(got[0].quantity, quantity);
    }
}

/// SPEC-0219, criterion 2: simple packing.
#[test]
fn simple_packing_is_decoded() {
    assert_eq!(packings("packing-simple"), [0, 0]);
    assert_file("packing-simple");
}

/// SPEC-0219, criterion 2: complex packing.
#[test]
fn complex_packing_is_decoded() {
    assert_eq!(packings("packing-complex"), [2, 2]);
    assert_file("packing-complex");
}

/// SPEC-0219, criterion 2: complex packing with spatial differencing.
#[test]
fn complex_packing_with_spatial_differencing_is_decoded() {
    assert_eq!(packings("gfs-atmos"), [3, 3, 3, 3]);
    assert_file("gfs-atmos");
}

/// SPEC-0219, criterion 2: JPEG 2000.
#[test]
fn jpeg_2000_packing_is_decoded() {
    assert_eq!(packings("gfs-wave"), [40, 40, 40]);
    assert_file("gfs-wave");
}

/// SPEC-0219, criterion 2: CCSDS.
#[test]
fn ccsds_packing_is_decoded() {
    assert_eq!(packings("ecmwf-wave"), [42, 42, 42, 42]);
    assert_file("ecmwf-wave");
}

/// SPEC-0219, criterion 2: PNG.
#[test]
fn png_packing_is_decoded() {
    assert_eq!(packings("packing-png"), [41, 41]);
    assert_file("packing-png");
}

/// SPEC-0219, criterion 2: a constant field has no data bits.
#[test]
fn a_constant_field_of_no_data_bits_is_decoded() {
    let grid = grid_section(
        3,
        2,
        (1_000_000, 0),
        (0, 2_000_000),
        (1_000_000, 1_000_000),
        0,
    );
    let got = fields(&pressure_on(grid, &[]));
    assert_eq!(got[0].values, vec![Some(0.0); 6]);
}

/// SPEC-0219, criterion 3: the wave files have land, which a bitmap marks as missing.
#[test]
fn points_the_bitmap_leaves_out_are_missing() {
    let mut missing = 0;
    for name in ["gfs-wave", "ecmwf-wave"] {
        let got = fields(&file(&format!("{name}.grib2")));
        let want = expected(name);
        assert_eq!(got.len(), want.len());
        for (field, message) in got.iter().zip(&want) {
            for &(latitude, longitude, value) in &message.points {
                if value.is_none() {
                    assert_eq!(field.values[index_at(field, latitude, longitude)], None);
                    missing += 1;
                }
            }
        }
    }
    assert!(missing > 0, "the files have missing points");
}

/// SPEC-0219, criterion 3: complex packing marks a missing point in the data itself (missing value
/// management 1), with no bitmap. Hand made: one group of 8 bits a value, all ones is missing.
#[test]
fn points_complex_packing_marks_as_missing_are_missing() {
    let grid = grid_section(
        3,
        2,
        (1_000_000, 0),
        (0, 2_000_000),
        (1_000_000, 1_000_000),
        0,
    );
    let template = pressure_on(grid, &[]);
    let mut parts = sections(&template);
    let mut five = vec![0, 0, 0, 0, 5];
    five.extend(6_u32.to_be_bytes());
    five.extend(2_u16.to_be_bytes()); // template 5.2
    five.extend([0; 8]); // reference 0, binary and decimal scale 0
    five.extend([8, 0, 1, 1]); // bits of group references, type, splitting, missing management
    five.extend([0; 8]); // substitute values
    five.extend(1_u32.to_be_bytes()); // one group
    five.extend([8, 0]); // group width reference and bits
    five.extend(6_u32.to_be_bytes()); // group length reference
    five.push(1); // length increment
    five.extend(6_u32.to_be_bytes()); // length of the last group
    five.push(0); // bits of scaled group lengths
    assert_eq!(five.len(), 47);
    // The group reference (0), then six values.
    let seven = vec![0, 0, 0, 0, 7, 0, 1, 2, 255, 4, 255, 6];
    parts[3] = five;
    parts[5] = seven;
    let got = fields(&assemble(0, &parts));
    let want = [
        (1.0, 0.0, Some(1.0)),
        (1.0, 1.0, Some(2.0)),
        (1.0, 2.0, None),
        (0.0, 0.0, Some(4.0)),
        (0.0, 1.0, None),
        (0.0, 2.0, Some(6.0)),
    ];
    assert_points(&got[0], &want);
}

/// SPEC-0219, criterion 4.
#[test]
fn a_file_scanned_south_to_north_puts_each_value_at_its_position() {
    assert_file("scan-south-up");
}

/// SPEC-0219, criterion 4.
#[test]
fn a_file_scanned_east_to_west_puts_each_value_at_its_position() {
    assert_file("scan-east-west");
}

/// SPEC-0219, criterion 4.
#[test]
fn a_file_scanned_in_both_reverse_directions_puts_each_value_at_its_position() {
    assert_file("scan-both");
}

/// SPEC-0219, criterion 4: all sixteen scanning modes of flag table 3.4 bits 1 to 4, including
/// columns first and alternating rows. South of the equator, where latitudes have the sign bit.
#[test]
fn every_scanning_mode_puts_each_value_at_its_position() {
    const COLUMNS: usize = 4;
    const ROWS: usize = 3;
    let values: Vec<u16> = (0..(COLUMNS * ROWS) as u16).collect();
    for mode in 0..16_u8 {
        let scan = mode << 4;
        let (west_first, south_first) = (scan & 0x80 != 0, scan & 0x40 != 0);
        let (columns_first, alternating) = (scan & 0x20 != 0, scan & 0x10 != 0);
        let latitudes = if south_first {
            (-12_000_000, -10_000_000)
        } else {
            (-10_000_000, -12_000_000)
        };
        let longitudes = if west_first {
            (23_000_000, 20_000_000)
        } else {
            (20_000_000, 23_000_000)
        };
        let grid = grid_section(
            COLUMNS as u32,
            ROWS as u32,
            (latitudes.0, longitudes.0),
            (latitudes.1, longitudes.1),
            (1_000_000, 1_000_000),
            scan,
        );
        let line = if columns_first { ROWS } else { COLUMNS };
        let want: Vec<_> = (0..COLUMNS * ROWS)
            .map(|k| {
                let across = k / line;
                let mut along = k % line;
                if alternating && across % 2 == 1 {
                    along = line - 1 - along;
                }
                let (i, j) = if columns_first {
                    (across, along)
                } else {
                    (along, across)
                };
                let (i, j) = (i as f64, j as f64);
                let latitude = latitudes.0 as f64 / 1e6 + if south_first { j } else { -j };
                let longitude = longitudes.0 as f64 / 1e6 + if west_first { -i } else { i };
                (latitude, longitude, Some(k as f64))
            })
            .collect();
        let got = fields(&pressure_on(grid, &values));
        assert_eq!(got.len(), 1, "scanning mode {scan:#04x}");
        assert_points(&got[0], &want);
    }
}

/// SPEC-0219, criteria 3 and 4: a bitmap is in scan order, so it moves with the values.
#[test]
fn missing_points_follow_the_scan_order() {
    let height = message("gfs-wave", 0);
    let three = section(&height, 3);
    let (first, last) = (three[46..50].to_vec(), three[55..59].to_vec());
    // The same data declared to run the other way in latitude: the field is mirrored.
    let mirrored = patch(&patch(&height, 3, 46, &last), 3, 55, &first);
    let mirrored = patch(&mirrored, 3, 71, &[0x40]);
    let want = &expected("gfs-wave")[0];
    let latitudes = want.points.iter().map(|p| p.0);
    let sum = latitudes.clone().fold(f64::MIN, f64::max) + latitudes.fold(f64::MAX, f64::min);
    let points: Vec<_> = want
        .points
        .iter()
        .map(|&(latitude, longitude, value)| (sum - latitude, longitude, value))
        .collect();
    assert_points(&fields(&mirrored)[0], &points);
}

/// SPEC-0219, criterion 4.
#[test]
fn a_grid_across_the_antimeridian_keeps_its_positions() {
    assert_file("antimeridian");
    let got = fields(&file("antimeridian.grib2"));
    assert!((got[0].grid.west.degrees() - 178.0).abs() <= TOLERANCE);
}

/// SPEC-0219, criterion 4.
#[test]
fn a_grid_that_starts_at_180_degrees_has_its_west_at_minus_180() {
    let grid = grid_section(
        3,
        2,
        (1_000_000, 180_000_000),
        (0, 182_000_000),
        (1_000_000, 1_000_000),
        0,
    );
    let got = fields(&pressure_on(grid, &[0, 1, 2, 3, 4, 5]));
    assert!((got[0].grid.west.degrees() + 180.0).abs() <= TOLERANCE);
    let want = [
        (1.0, 180.0, Some(0.0)),
        (1.0, 181.0, Some(1.0)),
        (1.0, 182.0, Some(2.0)),
        (0.0, 180.0, Some(3.0)),
        (0.0, 181.0, Some(4.0)),
        (0.0, 182.0, Some(5.0)),
    ];
    assert_points(&got[0], &want);
}

/// SPEC-0219, criterion 4: a grid may start at any longitude, here just west of Greenwich.
#[test]
fn a_grid_across_the_zero_meridian_keeps_its_positions() {
    let grid = grid_section(
        3,
        1,
        (0, 359_000_000),
        (0, 1_000_000),
        (1_000_000, 1_000_000),
        0,
    );
    let got = fields(&pressure_on(grid, &[7, 8, 9]));
    let want = [
        (0.0, 359.0, Some(7.0)),
        (0.0, 0.0, Some(8.0)),
        (0.0, 1.0, Some(9.0)),
    ];
    assert_points(&got[0], &want);
}

/// SPEC-0219, criterion 4: a grid may cover every longitude.
#[test]
fn a_grid_that_covers_every_longitude_keeps_its_positions() {
    let grid = grid_section(
        36,
        2,
        (10_000_000, 0),
        (0, 350_000_000),
        (10_000_000, 10_000_000),
        0,
    );
    let values: Vec<u16> = (0..72).collect();
    let got = fields(&pressure_on(grid, &values));
    let want: Vec<_> = (0..72_u32)
        .map(|k| {
            let latitude = 10.0 - f64::from(k / 36) * 10.0;
            (latitude, f64::from(k % 36) * 10.0, Some(f64::from(k)))
        })
        .collect();
    assert_points(&got[0], &want);
}

/// SPEC-0219, criterion 4: there is no position outside the grid.
#[test]
fn a_grid_has_positions_for_its_own_points_only() {
    let grid: Grid = fields(&file("gfs-atmos.grib2"))[0].grid;
    assert_eq!((grid.rows, grid.columns), (13, 13));
    assert!(grid.position(12, 12).is_some());
    assert_eq!(grid.position(13, 0), None);
    assert_eq!(grid.position(0, 13), None);
    assert_eq!(grid.position(usize::MAX, usize::MAX), None);
}

/// SPEC-0219, criterion 5: the flag "relative to the grid" changes nothing on a grid whose axes are
/// east and north.
#[test]
fn wind_relative_to_the_grid_is_taken_as_it_is() {
    let bytes: Vec<u8> = messages(&file("packing-simple.grib2"))
        .iter()
        .flat_map(|m| {
            let flags = section(m, 3)[54];
            patch(m, 3, 54, &[flags | 0x08])
        })
        .collect();
    let got = fields(&bytes);
    let want = expected("packing-simple");
    assert_eq!(got.len(), 2);
    for (field, message) in got.iter().zip(&want) {
        assert_field(field, message);
    }
}

/// SPEC-0219, criterion 5.
#[test]
fn one_wind_component_without_the_other_is_not_returned() {
    let east = file("lone-u.grib2");
    let north = message("packing-simple", 1);
    for bytes in [east, north] {
        assert_eq!(fields(&bytes), Vec::<Field>::new());
        assert_skipped(&bytes, &[(Skip::LoneWindComponent, 1)]);
    }
}

/// SPEC-0219, criterion 5: the other component must be of the same grid, time and forecast. Each
/// case changes only the northward component.
#[test]
fn wind_components_that_do_not_belong_together_are_not_paired() {
    let east = message("packing-simple", 0);
    let north = message("packing-simple", 1);
    let another_time = patch(&north, 4, 18, &27_u32.to_be_bytes());
    let another_model = patch(&north, 4, 13, &[81]);
    // Run six hours later with a forecast six hours shorter: the same valid time.
    let another_run = patch(&patch(&north, 1, 16, &[6]), 4, 18, &18_u32.to_be_bytes());
    let another_member = message("member", 1);
    let shifted = section(&north, 3);
    let first = u32::from_be_bytes(shifted[50..54].try_into().unwrap()) + 1_000_000;
    let last = u32::from_be_bytes(shifted[59..63].try_into().unwrap()) + 1_000_000;
    let another_grid = patch(
        &patch(&north, 3, 50, &first.to_be_bytes()),
        3,
        59,
        &last.to_be_bytes(),
    );
    for (what, other) in [
        ("time", another_time),
        ("model", another_model),
        ("run", another_run),
        ("member", another_member),
        ("grid", another_grid),
    ] {
        let bytes = [east.clone(), other].concat();
        assert_eq!(fields(&bytes).len(), 0, "another {what}");
        assert_skipped(&bytes, &[(Skip::LoneWindComponent, 2)]);
    }
}

/// SPEC-0219, criterion 5: the two components need not be next to each other or in this order.
#[test]
fn wind_components_pair_wherever_they_are_in_the_file() {
    let east = message("packing-simple", 0);
    let north = message("packing-simple", 1);
    let later = |m: &[u8]| patch(m, 4, 18, &27_u32.to_be_bytes());
    let pressure = message("gfs-atmos", 3);
    let bytes = [
        later(&north),
        pressure,
        east,
        later(&east_of(&north)),
        north,
    ]
    .concat();
    let got = fields(&bytes);
    let quantities: Vec<_> = got.iter().map(|f| f.quantity).collect();
    use Quantity::{Pressure, WindEastward, WindNorthward};
    assert_eq!(
        quantities,
        [
            WindNorthward,
            Pressure,
            WindEastward,
            WindEastward,
            WindNorthward
        ]
    );
    assert_skipped(&bytes, &[]);
}

/// The message with its quantity changed to the eastward wind.
fn east_of(message: &[u8]) -> Vec<u8> {
    patch(message, 4, 10, &[2])
}

/// SPEC-0219, criteria 1 and 10: a GRIB2 message may repeat sections 4 to 7, as NOAA does for the
/// two wind components.
#[test]
fn every_field_of_a_message_that_holds_several_is_read() {
    let east = sections(&message("packing-simple", 0));
    let north = sections(&message("packing-simple", 1));
    let parts = [east, north[2..].to_vec()].concat();
    let got = fields(&assemble(0, &parts));
    let want = expected("packing-simple");
    assert_eq!(got.len(), 2);
    for (field, message) in got.iter().zip(&want) {
        assert_field(field, message);
    }
}

/// SPEC-0219, criteria 3 and 10: bitmap indicator 254 repeats the bitmap defined before in the message.
#[test]
fn a_repeated_bitmap_marks_the_same_points_missing() {
    let height = sections(&message("gfs-wave", 0));
    let mut again = height.clone();
    let six = again.iter_mut().find(|s| s[4] == 6).unwrap();
    *six = vec![0, 0, 0, 0, 6, 254];
    let parts = [height, again[2..].to_vec()].concat();
    let got = fields(&assemble(10, &parts));
    let want = &expected("gfs-wave")[0];
    assert_eq!(got.len(), 2);
    for field in &got {
        assert_field(field, want);
    }
}

/// SPEC-0219: the fields can be decoded again from the same checked file, one at a time.
#[test]
fn fields_can_be_iterated_more_than_once() {
    let bytes = file("gfs-atmos.grib2");
    let forecast = read(&bytes).expect("read");
    assert_eq!(forecast.fields().count(), 4);
    assert_eq!(forecast.fields().count(), 4);
}

// SPEC-0223, criterion 7
#[test]
fn the_start_of_a_message_says_what_and_how_long_it_is() {
    let whole = message("gfs-atmos", 3);
    let file = read(&whole).expect("read");
    let field = file.fields().next().expect("a field").expect("decoded");
    let start = heading(&whole[..256.min(whole.len())]).expect("a heading");
    assert_eq!(start.length, whole.len() as u64);
    assert_eq!(start.quantity, Some(field.quantity));
    assert_eq!(start.run, field.identity.run);
    assert_eq!(start.valid, field.valid);
    // A quantity that is not read still says how long its message is.
    let other = patch(&whole, 4, 9, &[19, 200]);
    assert_eq!(
        heading(&other).map(|start| (start.length, start.quantity)),
        Ok((other.len() as u64, None))
    );
}

// SPEC-0223, criterion 7
#[test]
fn the_start_of_a_message_is_refused_and_never_panics() {
    let whole = message("gfs-atmos", 3);
    assert!(heading(b"no message").is_err());
    assert!(heading(&[]).is_err());
    // Cut before its product is said.
    assert!(heading(&whole[..60]).is_err());
    for end in 0..200.min(whole.len()) {
        let _ = heading(&whole[..end]);
    }
    for at in 0..200.min(whole.len()) {
        let mut damaged = whole.clone();
        damaged[at] ^= 0xFF;
        let _ = heading(&damaged);
    }
}
