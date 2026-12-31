//! SPEC-0225: the search for the nearest cells, on cells placed by hand.

use super::{Bins, NONE, spacing, stencil};

/// Cells in bins of `side` degrees, `rows` by `columns` of them from a corner.
fn bins(places: &[(f64, f64)], corner: (f64, f64), side: f64, rows: usize, columns: usize) -> Bins {
    let mut bins = Bins {
        south: corner.0,
        west: corner.1,
        side,
        rows,
        columns,
        starts: Vec::new(),
        cells: (0..places.len() as u32).collect(),
    };
    let mut cells = bins.cells.clone();
    cells.sort_by_key(|&cell| bins.of(places[cell as usize]));
    bins.cells = cells;
    bins.starts = (0..=rows * columns)
        .map(|bin| {
            let before = |&&place: &&(f64, f64)| bins.of(place) < bin;
            places.iter().filter(before).count()
        })
        .collect();
    bins
}

fn taken(stencil: [(u32, f32); 3]) -> Vec<u32> {
    let mut cells: Vec<u32> = stencil
        .iter()
        .map(|slot| slot.0)
        .filter(|&cell| cell != NONE)
        .collect();
    cells.sort_unstable();
    cells
}

// SPEC-0225, criterion 1
#[test]
fn a_place_past_the_edge_falls_in_the_last_bin() {
    let bins = bins(&[(0.5, 0.5)], (0.0, 0.0), 1.0, 3, 4);
    assert_eq!(bins.of((9.0, 0.5)), 8);
    assert_eq!(bins.of((0.5, 9.0)), 3);
}

// SPEC-0225, criterion 1
#[test]
fn the_cells_near_a_place_are_those_of_the_bins_in_reach() {
    // One cell in the middle of each bin, five by five.
    let places: Vec<(f64, f64)> = (0..25_u8)
        .map(|at| (f64::from(at / 5) + 0.5, f64::from(at % 5) + 0.5))
        .collect();
    let bins = bins(&places, (0.0, 0.0), 1.0, 5, 5);
    let near: Vec<u32> = bins.near((3.5, 3.5), 1.0, 1.0).collect();
    assert_eq!(near, [12, 13, 14, 17, 18, 19, 22, 23, 24]);
}

// SPEC-0225, criterion 1
#[test]
fn the_spacing_is_the_middle_of_the_distances_to_the_nearest_cell() {
    let line = [0.0, 1.0, 11.0, 21.0, 31.0].map(|longitude| (0.0, longitude));
    let apart = spacing(&line, &bins(&line, (0.0, 0.0), 10.0, 1, 4));
    assert_eq!(apart, Some(10.0));
}

// SPEC-0225, criterion 1
#[test]
fn a_neighbour_is_looked_for_three_bins_away() {
    let pair = [(0.0, 0.0), (0.0, 25.0)];
    let apart = spacing(&pair, &bins(&pair, (0.0, 0.0), 10.0, 1, 3));
    assert_eq!(apart, Some(25.0));
    // At 60 degrees north a degree of longitude is half as long.
    let pair = [(60.0, 0.0), (60.0, 50.0)];
    let apart = spacing(&pair, &bins(&pair, (60.0, 0.0), 10.0, 1, 6)).expect("a neighbour");
    assert!((apart - 25.0).abs() < 1e-9, "{apart}");
}

// SPEC-0225, criterion 1: of many cells, every so manieth one is measured.
#[test]
fn the_spacing_of_many_cells_is_of_a_sample_of_them() {
    let mut places = Vec::new();
    for at in 0..100_u8 {
        let (row, column) = (f64::from(at / 10), f64::from(at % 10));
        // The sampled cells are a tenth of a degree apart, the others two tenths.
        places.push((row * 0.1, column * 0.1));
        places.push((row * 0.2, 1.5 + column * 0.2));
    }
    // The first is alone, well west of the rest.
    places[0] = (0.0, -0.3);
    let apart = spacing(&places, &bins(&places, (0.0, -0.3), 0.2, 10, 19)).expect("cells");
    assert!((apart - 0.1).abs() < 1e-4, "{apart}");
}

// SPEC-0225, criterion 1
#[test]
fn a_point_takes_the_cells_within_twice_the_reach() {
    // Distances of 1, 18 and 18 degrees of latitude, at 60 degrees north.
    let places = [(61.0, 0.0), (60.0, 36.0), (78.0, 0.0)];
    let found = stencil(
        &places,
        &bins(&places, (60.0, 0.0), 1.0, 30, 50),
        (60.0, 0.0),
        10.0,
    );
    assert_eq!(taken(found), [0, 1, 2]);
    // The nearest weighs the most.
    assert!(found[0].1 > 0.99, "{found:?}");
    // One within the bins searched but farther than twice the reach is left out.
    let places = [(61.0, 0.0), (78.0, 34.0)];
    let found = stencil(
        &places,
        &bins(&places, (60.0, 0.0), 1.0, 30, 50),
        (60.0, 0.0),
        10.0,
    );
    assert_eq!(taken(found), [0]);
}

// SPEC-0225, criterion 1
#[test]
fn a_point_takes_a_value_up_to_the_reach_and_no_farther() {
    let places = [(1.0, 0.0)];
    let bins = bins(&places, (0.0, 0.0), 1.0, 3, 3);
    assert_eq!(taken(stencil(&places, &bins, (0.0, 0.0), 1.0)), [0]);
    assert!(taken(stencil(&places, &bins, (0.0, 0.0), 0.99)).is_empty());
}

// SPEC-0225, criterion 1: of cells equally far, the first found are kept.
#[test]
fn of_cells_equally_far_the_first_are_taken() {
    let places = [(-1.0, 1.0), (0.0, 2.0), (1.0, 1.0), (0.0, 0.0)];
    let bins = bins(&places, (-5.0, -5.0), 10.0, 1, 1);
    // On the equator, where all four are exactly one degree from the middle.
    let found = stencil(&places, &bins, (0.0, 1.0), 2.0);
    assert_eq!(taken(found), [0, 1, 2]);
}
