#![allow(clippy::expect_used)]

use engine_api::Position;
use proptest::prelude::*;

use super::{Grid, Stencil};

fn grid(south: f64, west: f64, step: f64, rows: usize, columns: usize) -> Grid {
    Grid {
        south,
        west,
        latitude_step: step,
        longitude_step: step,
        rows,
        columns,
    }
}

fn at(latitude: f64, longitude: f64) -> Position {
    Position::from_degrees(latitude, longitude).expect("position")
}

fn stencil(grid: &Grid, latitude: f64, longitude: f64) -> Stencil {
    grid.stencil(at(latitude, longitude)).expect("covered")
}

/// How much one point of the grid counts, over all the entries that name it.
fn weight(s: &Stencil, row: usize, column: usize) -> f64 {
    s.points
        .iter()
        .filter(|p| (p.0, p.1) == (row, column))
        .map(|p| p.2)
        .sum()
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} {b}");
}

/// SPEC-0220, criteria 2 and 3: on a point only that point counts.
#[test]
fn a_place_on_a_point_counts_that_point_alone() {
    let g = grid(10.0, 20.0, 1.0, 3, 4);
    for (row, column) in [(0, 0), (1, 2), (2, 3), (0, 3), (2, 0)] {
        let s = stencil(&g, 10.0 + row as f64, 20.0 + column as f64);
        assert!(s.on_point);
        close(weight(&s, row, column), 1.0);
        let nearest = s.points[s.nearest];
        assert_eq!((nearest.0, nearest.1), (row, column));
    }
}

/// SPEC-0220, criterion 3: the four points around a place, weighted by closeness.
#[test]
fn a_place_between_points_is_weighted_bilinearly() {
    let s = stencil(&grid(10.0, 20.0, 1.0, 3, 4), 11.25, 22.75);
    assert!(!s.on_point);
    close(weight(&s, 1, 2), 0.75 * 0.25);
    close(weight(&s, 1, 3), 0.75 * 0.75);
    close(weight(&s, 2, 2), 0.25 * 0.25);
    close(weight(&s, 2, 3), 0.25 * 0.75);
    let nearest = s.points[s.nearest];
    assert_eq!((nearest.0, nearest.1), (1, 3));
}

/// SPEC-0220, criterion 5: outside the grid there is nothing.
#[test]
fn a_place_outside_the_grid_is_not_covered() {
    let g = grid(10.0, 20.0, 1.0, 3, 4);
    for (latitude, longitude) in [(9.9, 21.0), (12.1, 21.0), (11.0, 19.9), (11.0, 23.1)] {
        assert_eq!(g.stencil(at(latitude, longitude)), None);
    }
}

/// SPEC-0220, criterion 5: a global grid has no seam, wherever it starts.
#[test]
fn a_grid_of_every_longitude_has_no_seam() {
    // Columns at -180, -90, 0 and 90.
    let s = stencil(&grid(0.0, -180.0, 90.0, 2, 4), 0.0, 135.0);
    close(weight(&s, 0, 3), 0.5);
    close(weight(&s, 0, 0), 0.5);
    // Columns at 0, 90, -180 and -90.
    let s = stencil(&grid(0.0, 0.0, 90.0, 2, 4), 0.0, -22.5);
    close(weight(&s, 0, 3), 0.25);
    close(weight(&s, 0, 0), 0.75);
}

/// SPEC-0220, criterion 5: a grid across the antimeridian covers both sides of it.
#[test]
fn a_grid_across_the_antimeridian_covers_both_sides() {
    let g = grid(8.0, 178.0, 0.5, 5, 9);
    close(weight(&stencil(&g, 8.0, -179.0), 0, 6), 1.0);
    close(weight(&stencil(&g, 8.0, 179.0), 0, 2), 1.0);
    assert_eq!(g.stencil(at(8.0, 177.0)), None);
    assert_eq!(g.stencil(at(8.0, -177.0)), None);
}

/// SPEC-0220, criterion 5: a grid with no points covers no place.
#[test]
fn an_empty_grid_covers_nothing() {
    for (rows, columns) in [(0, 0), (0, 4), (4, 0)] {
        let g = grid(0.0, 0.0, 1.0, rows, columns);
        assert_eq!(g.stencil(at(0.0, 0.0)), None);
    }
}

fn anything() -> impl Strategy<Value = f64> {
    prop_oneof![
        -400.0..400.0,
        Just(0.0),
        Just(f64::NAN),
        Just(f64::INFINITY),
        Just(f64::MIN_POSITIVE),
        Just(1e300),
    ]
}

proptest! {
    /// SPEC-0220, criteria 3 and 5: whatever the grid, no panic, and a stencil stays inside it.
    #[test]
    fn a_stencil_stays_inside_any_grid(
        south in anything(), west in anything(),
        latitude_step in anything(), longitude_step in anything(),
        rows in prop_oneof![0..5_usize, Just(usize::MAX)],
        columns in prop_oneof![0..5_usize, Just(usize::MAX)],
        latitude in -90.0..=90.0_f64, longitude in -180.0..=180.0_f64,
    ) {
        let g = Grid { south, west, latitude_step, longitude_step, rows, columns };
        if let Some(s) = g.stencil(at(latitude, longitude)) {
            for (row, column, weight) in s.points {
                prop_assert!(row < rows && column < columns);
                prop_assert!((-1e-9..=1.0 + 1e-9).contains(&weight));
            }
            let total: f64 = s.points.iter().map(|p| p.2).sum();
            prop_assert!((total - 1.0).abs() < 1e-9);
            prop_assert!(s.nearest < 4);
        }
    }

    /// SPEC-0220, criterion 5: a global grid covers every longitude between its rows.
    #[test]
    fn a_global_grid_covers_every_longitude(longitude in -180.0..=180.0_f64) {
        let g = grid(-10.0, 0.0, 10.0, 3, 36);
        prop_assert!(g.stencil(at(3.0, longitude)).is_some());
    }
}

/// SPEC-0220, criterion 5: the ends of a global grid as NOAA's wave model rounds them.
#[test]
fn a_global_grid_with_rounded_ends_has_no_seam() {
    let mut g = grid(-90.0, 0.0, 0.25, 721, 1440);
    g.longitude_step = 359.750_016 / 1439.0;
    assert!(g.is_global());
    let s = stencil(&g, 0.0, -0.125);
    assert!(weight(&s, 360, 1439) > 0.4 && weight(&s, 360, 0) > 0.4);
    assert!(!grid(0.0, 0.0, 0.25, 2, 1439).is_global());
}

/// SPEC-0220, criterion 8: what another field of the same step makes needless.
#[test]
fn a_grid_covers_another_only_with_all_its_area_and_no_coarser() {
    let wide = grid(10.0, 20.0, 0.5, 5, 5);
    assert!(wide.covers(&wide));
    assert!(wide.covers(&grid(10.5, 20.5, 0.5, 3, 3)));
    assert!(wide.covers(&grid(10.0, 20.0, 1.0, 3, 3)));
    assert!(!wide.covers(&grid(10.0, 20.0, 0.25, 3, 3)));
    for other in [
        grid(9.5, 20.0, 0.5, 3, 3),
        grid(10.0, 19.5, 0.5, 3, 3),
        grid(11.5, 20.0, 0.5, 3, 3),
        grid(10.0, 21.5, 0.5, 3, 3),
    ] {
        assert!(!wide.covers(&other), "{other:?}");
    }
    assert!(grid(10.0, -180.0, 0.5, 5, 720).covers(&grid(10.0, 179.0, 0.5, 3, 9)));
}

/// SPEC-0222, criterion 2: what is kept of a field holds the area and the points around it.
#[test]
fn a_part_of_a_field_holds_the_area_and_the_points_around_it() {
    let numbered = |grid: &Grid| {
        (0..grid.rows * grid.columns)
            .map(|at| Some(at as f32))
            .collect::<Vec<_>>()
    };
    let small = grid(10.0, 20.0, 1.0, 5, 5);
    let (part, values) = small
        .crop(&numbered(&small), (11.5, 12.5), (21.0, 22.5))
        .expect("inside");
    assert_eq!(
        (part.south, part.west, part.rows, part.columns),
        (11.0, 21.0, 3, 3)
    );
    assert_eq!(
        values,
        [6, 7, 8, 11, 12, 13, 16, 17, 18].map(|v| Some(v as f32))
    );
    // Partly outside: what there is.
    let (part, _) = small
        .crop(&numbered(&small), (8.0, 10.0), (18.0, 20.5))
        .expect("a corner");
    assert_eq!(
        (part.south, part.west, part.rows, part.columns),
        (10.0, 20.0, 1, 2)
    );
    let values = numbered(&small);
    assert!(small.crop(&values, (0.0, 5.0), (20.0, 22.0)).is_none());
    assert!(small.crop(&values, (10.0, 12.0), (30.0, 35.0)).is_none());

    // Round the globe: across the seam of the columns, and across 180 degrees.
    let global = grid(0.0, -180.0, 90.0, 2, 4);
    let values = numbered(&global);
    let (part, kept) = global
        .crop(&values, (0.0, 90.0), (100.0, -100.0))
        .expect("across 180");
    assert_eq!((part.west, part.columns), (90.0, 3));
    assert_eq!(kept, [3, 0, 1, 7, 4, 5].map(|v| Some(v as f32)));
    let (part, _) = global
        .crop(&values, (0.0, 90.0), (-180.0, 180.0))
        .expect("all of it");
    assert_eq!((part.west, part.columns), (-180.0, 4));
}

proptest! {
    /// SPEC-0222, criterion 2: whatever the area, a part has its own size and the field's values.
    #[test]
    fn any_part_of_a_field_keeps_its_values(
        south in -100.0..100.0_f64,
        height in 0.0..60.0_f64,
        west in -200.0..200.0_f64,
        east in -200.0..200.0_f64,
        columns in 1..9_usize,
        global in any::<bool>(),
    ) {
        let step = if global { 360.0 / columns as f64 } else { 7.0 };
        let whole = Grid {
            south: -10.0,
            west: 150.0,
            latitude_step: 10.0,
            longitude_step: step,
            rows: 4,
            columns,
        };
        let values: Vec<_> = (0..4 * columns).map(|at| Some(at as f32)).collect();
        if let Some((part, kept)) = whole.crop(&values, (south, south + height), (west, east)) {
            prop_assert_eq!(kept.len(), part.rows * part.columns);
            prop_assert!(part.rows <= whole.rows && part.columns <= whole.columns);
            prop_assert!((-180.0..180.0).contains(&part.west));
            let row = ((part.south - whole.south) / 10.0).round() as usize;
            let column = ((part.west - whole.west).rem_euclid(360.0) / step).round() as usize;
            prop_assert_eq!(kept[0], values[row * columns + column % columns]);
        }
    }
}
