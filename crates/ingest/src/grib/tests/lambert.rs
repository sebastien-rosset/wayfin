//! SPEC-0224: Lambert conformal grids, against a field of HRRR resampled independently with PROJ
//! from the positions and values ecCodes reads (`hrrr-lambert.expected-resampled`).

use super::super::{Field, Quantity, Skip, read};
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
    // A spacing that would make a grid larger than the limit of points once resampled.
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
