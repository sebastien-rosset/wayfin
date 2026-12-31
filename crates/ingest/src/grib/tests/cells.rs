//! SPEC-0225: unstructured grids, against cells of ICON-EU resampled independently with numpy from
//! the positions and values ecCodes reads (`icon-cells.expected-resampled`).

use super::super::{Field, Quantity, Skip, read};
use super::support::*;

fn fields(bytes: &[u8]) -> Vec<Field> {
    let file = read(bytes).expect("read");
    let fields: Result<Vec<_>, _> = file.fields().collect();
    fields.expect("decoded")
}

/// The messages of the file from `first` on, one after another.
fn from(first: usize) -> Vec<u8> {
    messages(&file("icon-cells.grib2"))[first..].concat()
}

// SPEC-0225, criterion 1
#[test]
fn fields_of_cells_are_read_on_a_grid_of_latitude_and_longitude() {
    let file_read = read(&from(0)).map(|file| file.skipped().to_vec());
    assert_eq!(file_read, Ok(Vec::new()));
    let fields = fields(&from(0));
    let quantities = [
        (Quantity::WindEastward, 0.02),
        (Quantity::WindNorthward, 0.02),
        (Quantity::Gust, 0.02),
        (Quantity::Pressure, 1.0),
    ];
    assert_eq!(fields.len(), 4);
    let expected = String::from_utf8(file("icon-cells.expected-resampled")).expect("text");
    let mut lines = expected.lines();
    let grid: Vec<f64> = lines
        .next()
        .expect("the grid")
        .split_whitespace()
        .skip(1)
        .map(|word| word.parse().expect("a number"))
        .collect();
    let first = &fields[0].grid;
    assert!((first.south.degrees() - grid[0]).abs() < 1e-6);
    assert!((first.west.degrees() - grid[1]).abs() < 1e-6);
    assert!((first.latitude_step.degrees() - grid[2]).abs() < 1e-9);
    assert!((first.longitude_step.degrees() - grid[2]).abs() < 1e-9);
    assert_eq!(
        (first.rows as f64, first.columns as f64),
        (grid[3], grid[4])
    );
    let (mut checked, mut missing) = (0, 0);
    for line in lines {
        let words: Vec<&str> = line.split_whitespace().collect();
        let row: usize = words[0].parse().expect("a row");
        let column: usize = words[1].parse().expect("a column");
        for (at, (quantity, within)) in quantities.into_iter().enumerate() {
            let field = fields
                .iter()
                .find(|field| field.quantity == quantity)
                .expect("the field");
            let value = field.values[row * field.grid.columns + column];
            if words[2] == "none" {
                assert_eq!(value, None, "{line} {quantity:?}");
                missing += 1;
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
    assert!(checked > 100 && missing > 0, "{checked} {missing}");
}

// SPEC-0225, criterion 2
#[test]
fn fields_of_cells_without_their_positions_are_skipped() {
    let skipped = |bytes: &[u8]| {
        let file = read(bytes).expect("read");
        assert_eq!(file.fields().count(), 0);
        file.skipped().to_vec()
    };
    // Neither position, then the latitude only.
    assert_eq!(skipped(&from(2)), [(Skip::Grid, 4)]);
    let parts = messages(&file("icon-cells.grib2"));
    let lone = [&parts[0][..], &from(2)].concat();
    assert_eq!(skipped(&lone), [(Skip::Grid, 4)]);
    // Positions of another grid: octet 20 of section 3 is the first of the grid's name.
    let other = [
        patch(&parts[0], 3, 19, &[1]),
        patch(&parts[1], 3, 19, &[1]),
        from(2),
    ]
    .concat();
    assert_eq!(skipped(&other), [(Skip::Grid, 4)]);
    // Every cell in one place.
    let mut same = section(&parts[0], 5);
    // No bits a value: all are the reference.
    same[19] = 0;
    let mut sections = sections(&parts[0]);
    for part in &mut sections {
        match part[4] {
            5 => part.clone_from(&same),
            7 => *part = vec![0, 0, 0, 5, 7],
            _ => {}
        }
    }
    let flat = [assemble(parts[0][6], &sections), from(1)].concat();
    assert_eq!(skipped(&flat), [(Skip::Grid, 4)]);
}

// SPEC-0225, criterion 2
#[test]
fn damaged_cell_messages_do_not_panic() {
    let parts = messages(&file("icon-cells.grib2"));
    for damaged_part in [0, 2] {
        for at in 16..120 {
            for value in [0, 1, 0x7F, 0x80, 0xFF] {
                let mut parts = parts.clone();
                parts[damaged_part][at] = value;
                if let Ok(file) = read(&parts.concat()) {
                    for field in file.fields() {
                        let _ = field;
                    }
                }
            }
        }
    }
}
