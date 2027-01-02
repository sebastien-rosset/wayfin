//! SPEC-0341: polar stereographic and Mercator grids. The files are written by ecCodes, which also
//! says where their points are and which way the grid's x axis points there
//! (`tests/grib2/projected.py`). The pressure is a function of the place alone, so a resampled
//! value can be checked without any projection.

use super::super::{Field, Quantity, Skip, read};
use super::support::*;

const NAMES: [&str; 4] = ["polar-north", "polar-pole", "polar-south", "mercator"];

fn pressure_at(latitude: f64, longitude: f64) -> f64 {
    let (latitude, longitude) = (latitude.to_radians(), longitude.to_radians());
    101_000.0 + 2_000.0 * latitude.cos() * longitude.cos() + 1_000.0 * latitude.sin()
}

fn of(bytes: &[u8], quantity: Quantity) -> Field {
    let file = read(bytes).expect("read");
    assert_eq!(file.skipped(), []);
    let field = file
        .fields()
        .map(|field| field.expect("decoded"))
        .find(|field| field.quantity == quantity);
    field.expect("the field")
}

/// The latitude, longitude and x axis direction of some points of the file's grid.
fn places(name: &str) -> Vec<(f64, f64, f64)> {
    let text = String::from_utf8(file(&format!("{name}.expected-places"))).expect("text");
    text.lines()
        .skip(1)
        .map(|line| {
            let mut words = line
                .split_whitespace()
                .map(|w| w.parse().expect("a number"));
            let mut next = || words.next().expect("three numbers");
            (next(), next(), next())
        })
        .collect()
}

/// The point of the resampled grid nearest a place, and its place.
fn nearest(field: &Field, latitude: f64, longitude: f64) -> (usize, f64, f64) {
    let grid = field.grid;
    let row = ((latitude - grid.south.degrees()) / grid.latitude_step.degrees()).round();
    let east = (longitude - grid.west.degrees()).rem_euclid(360.0);
    let column = (east / grid.longitude_step.degrees()).round() as usize % grid.columns;
    let row = (row.max(0.0) as usize).min(grid.rows - 1);
    (
        row * grid.columns + column,
        grid.south.degrees() + row as f64 * grid.latitude_step.degrees(),
        grid.west.degrees() + column as f64 * grid.longitude_step.degrees(),
    )
}

// SPEC-0341, criterion 1
#[test]
fn values_are_where_the_files_points_are() {
    for name in NAMES {
        let field = of(&file(&format!("{name}.grib2")), Quantity::Pressure);
        let mut checked = 0;
        for at in 0..field.grid.rows * field.grid.columns {
            let Some(value) = field.values[at] else {
                continue;
            };
            let (row, column) = (at / field.grid.columns, at % field.grid.columns);
            let latitude =
                field.grid.south.degrees() + row as f64 * field.grid.latitude_step.degrees();
            let longitude =
                field.grid.west.degrees() + column as f64 * field.grid.longitude_step.degrees();
            let expected = pressure_at(latitude, longitude);
            assert!(
                (f64::from(value) - expected).abs() < 1.0,
                "{name} {latitude} {longitude}: {value} {expected}"
            );
            checked += 1;
        }
        assert!(checked > 500, "{name} {checked}");
        // Every point of the file is inside the resampled grid, and has a value near it.
        for (latitude, longitude, _) in places(name) {
            let (at, ..) = nearest(&field, latitude, longitude);
            let around = [at, at + 1, at.saturating_sub(1)];
            let above = around.map(|at| at + field.grid.columns);
            let below = around.map(|at| at.saturating_sub(field.grid.columns));
            assert!(
                around.into_iter().chain(above).chain(below).any(|at| field
                    .values
                    .get(at)
                    .copied()
                    .flatten()
                    .is_some()),
                "{name} {latitude} {longitude}"
            );
        }
    }
}

// SPEC-0341, criterion 2
#[test]
fn winds_along_the_grid_are_turned_to_east_and_north() {
    for name in NAMES {
        let bytes = file(&format!("{name}.grib2"));
        let east = of(&bytes, Quantity::WindEastward);
        let north = of(&bytes, Quantity::WindNorthward);
        let mut checked = 0;
        // At the pole itself east and north have no meaning.
        for (latitude, longitude, direction) in places(name)
            .into_iter()
            .filter(|place| place.0.abs() < 85.0)
        {
            let (at, ..) = nearest(&east, latitude, longitude);
            let (Some(u), Some(v)) = (east.values[at], north.values[at]) else {
                continue;
            };
            let (u, v) = (f64::from(u), f64::from(v));
            assert!((u.hypot(v) - 10.0).abs() < 0.05, "{name} {u} {v}");
            let off = (v.atan2(u).to_degrees() - direction + 180.0).rem_euclid(360.0) - 180.0;
            assert!(off.abs() < 3.0, "{name} {latitude} {longitude}: {off}");
            checked += 1;
        }
        assert!(checked > 10, "{name} {checked}");
    }
}

// SPEC-0341, criterion 3
#[test]
fn a_grid_round_a_pole_has_every_longitude() {
    let field = of(&file("polar-pole.grib2"), Quantity::Pressure);
    let grid = field.grid;
    assert!((grid.longitude_step.degrees() * grid.columns as f64 - 360.0).abs() < 1e-6);
    let north = grid.south.degrees() + grid.latitude_step.degrees() * (grid.rows - 1) as f64;
    assert!((north - 90.0).abs() < 1e-6, "{north}");
    let (at, ..) = nearest(&field, 90.0, 0.0);
    assert!(field.values[at].is_some());
}

// SPEC-0341, criterion 4
#[test]
fn a_grid_of_a_kind_not_read_is_skipped() {
    let polar = message("polar-north", 0);
    let mercator = message("mercator", 0);
    // Octets of section 3, counted from 0.
    let cases: [(&str, &[u8], usize, &[u8]); 8] = [
        ("an ellipsoid", &polar, 14, &[2]),
        ("two poles", &polar, 63, &[0x40]),
        ("scanned southward", &polar, 64, &[0]),
        ("no spacing", &polar, 55, &[0, 0, 0, 0]),
        ("an ellipsoid", &mercator, 14, &[2]),
        ("scanned southward", &mercator, 59, &[0]),
        ("turned", &mercator, 60, &[0, 0x0F, 0x42, 0x40]),
        ("no spacing", &mercator, 64, &[0, 0, 0, 0]),
    ];
    for (what, message, at, bytes) in cases {
        let changed = patch(message, 3, at, bytes);
        let file = read(&changed).unwrap_or_else(|why| panic!("{what}: {why:?}"));
        assert_eq!(file.skipped(), [(Skip::Grid, 1)], "{what}");
    }
}

// SPEC-0341, criterion 4
#[test]
fn damaged_projected_messages_do_not_panic() {
    for name in NAMES {
        let whole = message(name, 0);
        for at in 16..140 {
            for value in [0, 1, 0x40, 0x7F, 0x80, 0xFF] {
                let mut damaged = whole.clone();
                damaged[at] = value;
                if let Ok(file) = read(&damaged) {
                    for field in file.fields() {
                        let _ = field;
                    }
                }
            }
        }
    }
}

// SPEC-0355, criterion 4: on a resampled grid a type is a point's own, never a mean of codes.
#[test]
fn a_type_on_a_projected_grid_is_that_of_the_nearest_point() {
    for name in NAMES {
        let pressure = message(name, 0);
        let count = u32::from_be_bytes(section(&pressure, 3)[6..10].try_into().expect("4"));
        // Rain and snow in turn, simple packed in whole numbers: a mean would be freezing rain.
        let mut five = vec![0, 0, 0, 0, 5];
        five.extend(count.to_be_bytes());
        five.extend([0, 0]);
        five.extend(0.0_f32.to_be_bytes());
        five.extend([0, 0, 0, 0, 8, 0]);
        let mut seven = vec![0, 0, 0, 0, 7];
        seven.extend((0..count).map(|at| if at % 2 == 0 { 1_u8 } else { 5 }));
        let changed: Vec<Vec<u8>> = sections(&pressure)
            .into_iter()
            .map(|part| match part[4] {
                5 => five.clone(),
                7 => seven.clone(),
                _ => part,
            })
            .collect();
        let types = assemble(pressure[6], &changed);
        let types = patch(&patch(&types, 4, 9, &[1, 19]), 4, 22, &[1]);
        let field = of(&types, Quantity::PrecipitationType);
        let mut seen = [false; 2];
        for value in field.values.iter().flatten() {
            assert!(*value == 1.0 || *value == 3.0, "{name}: {value}");
            seen[usize::from(*value == 3.0)] = true;
        }
        assert_eq!(seen, [true, true], "{name}");
    }
}
