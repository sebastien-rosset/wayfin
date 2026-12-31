//! SPEC-0224: Lambert conformal grids, against a field of HRRR resampled independently with PROJ
//! from the positions and values ecCodes reads (`hrrr-lambert.expected-resampled`).

use super::super::{Field, Limits, Quantity, Skip, read, read_with};
use super::support::*;

fn fields(bytes: &[u8]) -> Vec<Field> {
    let file = read(bytes).expect("read");
    let fields: Result<Vec<_>, _> = file.fields().collect();
    fields.expect("decoded")
}

// SPEC-0224, criterion 1
#[test]
fn a_lambert_field_is_read_on_a_grid_of_latitude_and_longitude() {
    let fields = fields(&file("hrrr-lambert.grib2"));
    let of = |quantity| {
        fields
            .iter()
            .find(|field| field.quantity == quantity)
            .expect("the field")
    };
    let expected = String::from_utf8(file("hrrr-lambert.expected-resampled")).expect("text");
    let mut lines = expected.lines();
    let grid: Vec<f64> = lines
        .next()
        .expect("the grid")
        .split_whitespace()
        .skip(1)
        .map(|word| word.parse().expect("a number"))
        .collect();
    let wind = of(Quantity::WindEastward);
    assert!((wind.grid.south.degrees() - grid[0]).abs() < 1e-6);
    assert!((wind.grid.west.degrees() - grid[1]).abs() < 1e-6);
    assert!((wind.grid.latitude_step.degrees() - grid[2]).abs() < 1e-9);
    assert!((wind.grid.longitude_step.degrees() - grid[2]).abs() < 1e-9);
    assert_eq!(
        (wind.grid.rows as f64, wind.grid.columns as f64),
        (grid[3], grid[4])
    );
    let quantities = [
        (Quantity::WindEastward, 0.02),
        (Quantity::WindNorthward, 0.02),
        (Quantity::Gust, 0.02),
        (Quantity::Pressure, 1.0),
    ];
    let mut checked = 0;
    for line in lines {
        let words: Vec<&str> = line.split_whitespace().collect();
        let row: usize = words[0].parse().expect("a row");
        let column: usize = words[1].parse().expect("a column");
        for (at, (quantity, within)) in quantities.into_iter().enumerate() {
            let field = of(quantity);
            let value = field.values[row * field.grid.columns + column];
            if words[2] == "none" {
                assert_eq!(value, None, "{line} {quantity:?}");
            } else {
                let expected: f32 = words[2 + at].parse().expect("a value");
                let value = value.expect("a value");
                assert!(
                    (value - expected).abs() < within,
                    "{line} {quantity:?} {value}"
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 100);
}

// SPEC-0224, criterion 2
#[test]
fn a_lambert_grid_not_read_is_skipped() {
    let pressure = message("hrrr-lambert", 1);
    let cases: [(&str, usize, &[u8]); 5] = [
        // Octets of section 3: the shape of the earth, the latitude of the true spacing, the
        // projection centre, the scanning mode and a spacing of zero.
        ("an ellipsoid", 14, &[2]),
        ("spacing elsewhere", 47, &[0, 0x1E, 0x84, 0x80]),
        ("from the South Pole", 63, &[0x80]),
        ("scanned southward", 64, &[0]),
        ("no spacing", 55, &[0, 0, 0, 0]),
    ];
    for (what, at, bytes) in cases {
        let changed = patch(&pressure, 3, at, bytes);
        let file = read(&changed).unwrap_or_else(|why| panic!("{what}: {why:?}"));
        assert_eq!(file.skipped(), [(Skip::Grid, 1)], "{what}");
    }
    // A spacing of 1000 km is none of a forecast.
    let huge = patch(&pressure, 3, 55, &[0x3B, 0x9A, 0xCA, 0x00]);
    assert_eq!(read(&huge).expect("read").skipped(), [(Skip::Grid, 1)]);
}

// SPEC-0224, criterion 2
#[test]
fn damaged_lambert_messages_do_not_panic() {
    let pressure = message("hrrr-lambert", 1);
    for at in 16..140 {
        for value in [0, 1, 0x7F, 0x80, 0xFF] {
            let mut damaged = pressure.clone();
            damaged[at] = value;
            if let Ok(file) = read(&damaged) {
                for field in file.fields() {
                    let _ = field;
                }
            }
        }
    }
}

fn value_at(field: &Field, latitude: f64, longitude: f64) -> Option<f32> {
    let at = |from: f64, to: f64, step: f64| ((to - from) / step).round() as usize;
    let row = at(
        field.grid.south.degrees(),
        latitude,
        field.grid.latitude_step.degrees(),
    );
    let column = at(
        field.grid.west.degrees(),
        longitude,
        field.grid.longitude_step.degrees(),
    );
    field.values[row * field.grid.columns + column]
}

// SPEC-0224, criterion 2: more points once resampled than the limit, or than the file's points
// warrant.
#[test]
fn a_lambert_grid_too_large_once_resampled_is_skipped() {
    let pressure = message("hrrr-lambert", 1);
    // The file has 8649 points and its grid of latitude and longitude 19380.
    let limits = Limits {
        points: 10_000,
        ..Limits::default()
    };
    let skipped = read_with(&pressure, limits).expect("read");
    assert_eq!(skipped.skipped(), [(Skip::Grid, 1)]);
    // Rows 100 km apart and columns 100 m apart would take hundreds of points for each.
    let stretched = patch(&pressure, 3, 55, &100_000_u32.to_be_bytes());
    let stretched = patch(&stretched, 3, 59, &100_000_000_u32.to_be_bytes());
    assert_eq!(read(&stretched).expect("read").skipped(), [(Skip::Grid, 1)]);
}

// SPEC-0224, criterion 1: a cone that cuts the sphere in two parallels, against PROJ.
#[test]
fn a_cone_through_two_parallels_is_read() {
    let pressure = message("hrrr-lambert", 1);
    let secant = patch(&pressure, 3, 47, &30_000_000_u32.to_be_bytes());
    let secant = patch(&secant, 3, 65, &30_000_000_u32.to_be_bytes());
    let secant = patch(&secant, 3, 69, &50_000_000_u32.to_be_bytes());
    let field = &fields(&secant)[0];
    for (latitude, longitude, expected) in
        [(47.844, -123.687, 99_509.08), (47.277, -122.175, 99_711.86)]
    {
        let value = value_at(field, latitude, longitude).expect("a value");
        assert!((value - expected).abs() < 1.0, "{value} {expected}");
    }
}

// SPEC-0224, criterion 1: winds that are already east and north are not turned.
#[test]
fn winds_not_along_the_axes_are_not_turned() {
    let turned = fields(&file("hrrr-lambert.grib2"));
    let mut bytes = Vec::new();
    for index in 0..4 {
        bytes.extend(patch(&message("hrrr-lambert", index), 3, 46, &[0]));
    }
    let straight = fields(&bytes);
    let of = |fields: &[Field], quantity| {
        let field = fields.iter().find(|field| field.quantity == quantity);
        value_at(field.expect("the field"), 47.844, -123.687).expect("a value")
    };
    let (east, north) = (Quantity::WindEastward, Quantity::WindNorthward);
    let speed = |fields| of(fields, east).hypot(of(fields, north));
    assert!((speed(&turned[..]) - speed(&straight[..])).abs() < 1e-3);
    // The cone turns by 0.62 of 26 degrees here.
    let turn = of(&turned, north).atan2(of(&turned, east))
        - of(&straight, north).atan2(of(&straight, east));
    assert!((turn.to_degrees().abs() - 16.3).abs() < 0.2, "{turn}");
}

// SPEC-0224, criterion 1: a grid across the antimeridian is the same grid turned around the pole.
#[test]
fn a_lambert_grid_across_the_antimeridian_is_read() {
    let pressure = message("hrrr-lambert", 1);
    // 2100 steps of 0.027 degrees to the west.
    let shift = 56_700_000_u32;
    let number = |at: usize| {
        let section = section(&pressure, 3);
        u32::from_be_bytes(section[at..at + 4].try_into().expect("4"))
    };
    let moved = patch(&pressure, 3, 42, &(number(42) - shift).to_be_bytes());
    let moved = patch(&moved, 3, 51, &(number(51) - shift).to_be_bytes());
    let (before, after) = (&fields(&pressure)[0], &fields(&moved)[0]);
    let west = after.grid.west.degrees();
    assert!(
        (west - (before.grid.west.degrees() - 56.7 + 360.0)).abs() < 1e-6,
        "{west}"
    );
    assert_eq!(after.grid.columns, before.grid.columns);
    assert_eq!(after.values, before.values);
}
