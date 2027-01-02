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

/// A message with other values, one for each cell, simple packed to a thousandth.
fn with_values(message: &[u8], values: &[f32]) -> Vec<u8> {
    let count = u32::try_from(values.len()).expect("few").to_be_bytes();
    let mut five = vec![0, 0, 0, 0, 5];
    five.extend(count);
    five.extend([0, 0]);
    five.extend((-360_000.0_f32).to_be_bytes());
    five.extend([0, 0, 0, 3, 32, 0]);
    five[3] = u8::try_from(five.len()).expect("short");
    let mut seven = u32::try_from(values.len() * 4 + 5)
        .expect("few")
        .to_be_bytes()
        .to_vec();
    seven.push(7);
    for value in values {
        let packed = ((f64::from(*value) + 360.0) * 1_000.0).round() as u32;
        seven.extend(packed.to_be_bytes());
    }
    let mut sections = sections(message);
    for part in &mut sections {
        match part[4] {
            3 => part[6..10].copy_from_slice(&count),
            5 => part.clone_from(&five),
            7 => part.clone_from(&seven),
            _ => {}
        }
    }
    assemble(message[6], &sections)
}

/// Cells a twentieth of a degree apart in a square from a corner, and a pressure on each.
fn square_of_cells(corner: (f32, f32), side: u16) -> Vec<u8> {
    let parts = messages(&file("icon-cells.grib2"));
    let places: Vec<(f32, f32)> = (0..side * side)
        .map(|at| {
            let (row, column) = (f32::from(at / side), f32::from(at % side));
            let longitude = corner.1 + column * 0.05;
            let longitude = if longitude > 180.0 {
                longitude - 360.0
            } else {
                longitude
            };
            (corner.0 + row * 0.05, longitude)
        })
        .collect();
    let latitudes: Vec<f32> = places.iter().map(|place| place.0).collect();
    let longitudes: Vec<f32> = places.iter().map(|place| place.1).collect();
    let pressures = vec![100_000.0; places.len()];
    [
        with_values(&parts[0], &latitudes),
        with_values(&parts[1], &longitudes),
        with_values(&parts[5], &pressures),
    ]
    .concat()
}

// SPEC-0225, criterion 1: cells either side of the antimeridian are one grid.
#[test]
fn cells_across_the_antimeridian_are_one_grid() {
    let field = &fields(&square_of_cells((50.0, 179.5), 21))[0];
    assert!((field.grid.west.degrees() - 179.5).abs() < 1e-3);
    // A degree from west to east, at a step of a thirty-second.
    assert_eq!(field.grid.columns, 33);
    let present = field.values.iter().filter(|value| value.is_some()).count();
    assert_eq!(present, field.values.len());
    for value in field.values.iter().flatten() {
        assert!((value - 100_000.0).abs() < 1.0, "{value}");
    }
}

// SPEC-0225, criterion 1: directions either side of north average to north.
#[test]
fn a_direction_is_resampled_around_north() {
    let parts = messages(&file("icon-cells.grib2"));
    let square = messages(&square_of_cells((50.0, 0.0), 10));
    let directions: Vec<f32> = (0..100)
        .map(|at| if at % 2 == 0 { 359.0 } else { 1.0 })
        .collect();
    // A mean wave direction at the surface: discipline 10, category 0, number 14.
    let mut waves = with_values(&parts[5], &directions);
    waves[6] = 10;
    let waves = patch(&patch(&waves, 4, 9, &[0, 14]), 4, 22, &[1]);
    let bytes = [&square[0][..], &square[1], &waves].concat();
    let field = &fields(&bytes)[0];
    assert_eq!(field.quantity, Quantity::MeanWaveDirection);
    for value in field.values.iter().flatten() {
        let from_north = value.min(std::f32::consts::TAU - value);
        assert!(from_north.to_degrees() < 1.01, "{value}");
    }
}

// SPEC-0225, criterion 2
#[test]
fn grids_of_cells_outside_the_limits_are_skipped() {
    let parts = messages(&file("icon-cells.grib2"));
    let skipped = |bytes: &[u8]| read(bytes).expect("read").skipped().to_vec();
    let square = messages(&square_of_cells((50.0, 0.0), 10));
    let [latitude, longitude, pressure] = [&square[0], &square[1], &square[2]];
    // Longitudes only, then positions of another count.
    let lone = [&longitude[..], pressure].concat();
    assert_eq!(skipped(&lone), [(Skip::Grid, 1)]);
    let other = [&parts[0][..], &parts[1], pressure].concat();
    assert_eq!(skipped(&other), [(Skip::Grid, 1)]);
    // More than 64 cells in one place, among others spread out.
    let mut places = vec![50.0_f32; 100];
    places.extend((0..100_u8).map(|at| 50.0 + f32::from(at) * 0.05));
    let spread = [
        with_values(latitude, &places),
        with_values(longitude, &places),
        with_values(pressure, &places),
    ];
    assert_eq!(skipped(&spread.concat()), [(Skip::Grid, 1)]);
    // Cells more than a degree apart.
    let apart: Vec<f32> = (0..100_u8).map(|at| f32::from(at / 10) * 2.0).collect();
    let along: Vec<f32> = (0..100_u8).map(|at| f32::from(at % 10) * 2.0).collect();
    let coarse = [
        with_values(latitude, &apart),
        with_values(longitude, &along),
        pressure.clone(),
    ];
    assert_eq!(skipped(&coarse.concat()), [(Skip::Grid, 1)]);
    // Around the world.
    let ring: Vec<f32> = (0..400_u16).map(|at| f32::from(at) * 0.9 - 180.0).collect();
    let level: Vec<f32> = (0..400_u16).map(|at| f32::from(at % 2) * 0.9).collect();
    let world = [
        with_values(latitude, &level),
        with_values(longitude, &ring),
        with_values(pressure, &level),
    ];
    assert_eq!(skipped(&world.concat()), [(Skip::Grid, 1)]);
}

// SPEC-0225, criterion 2: the fifth grid of a file is not placed.
#[test]
fn no_more_than_four_grids_of_cells_are_placed() {
    let square = square_of_cells((50.0, 0.0), 10);
    let bytes: Vec<u8> = (1..=5_u8)
        .flat_map(|name| {
            messages(&square)
                .into_iter()
                .flat_map(move |message| patch(&message, 3, 19, &[name]))
        })
        .collect();
    let file = read(&bytes).expect("read");
    assert_eq!(file.skipped(), [(Skip::Grid, 1)]);
    assert_eq!(file.fields().count(), 4);
}

// SPEC-0355, criterion 4: a type is that of the nearest cell, never a mean of codes.
#[test]
fn a_type_of_cells_is_that_of_the_nearest_cell() {
    let parts = messages(&file("icon-cells.grib2"));
    let square = messages(&square_of_cells((50.0, 0.0), 10));
    // Rain and snow in turn: a mean would be freezing rain, which is nowhere.
    let codes: Vec<f32> = (0..100)
        .map(|at| if at % 2 == 0 { 1.0 } else { 5.0 })
        .collect();
    let types = with_values(&parts[5], &codes);
    let types = patch(&patch(&types, 4, 9, &[1, 19]), 4, 22, &[1]);
    let bytes = [&square[0][..], &square[1], &types].concat();
    let field = &fields(&bytes)[0];
    assert_eq!(field.quantity, Quantity::PrecipitationType);
    let mut seen = [false; 2];
    for value in field.values.iter().flatten() {
        assert!(*value == 1.0 || *value == 3.0, "{value}");
        seen[usize::from(*value == 3.0)] = true;
    }
    assert_eq!(seen, [true, true]);
}
