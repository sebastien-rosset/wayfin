//! SPEC-0322, criteria 1 to 6: the arithmetic of the cut, by number.

#![allow(clippy::unwrap_used, clippy::float_cmp)]

use super::*;

fn near(found: &[At], expected: &[At]) {
    assert_eq!(found.len(), expected.len(), "{found:?}");
    for (a, b) in found.iter().zip(expected) {
        assert!(
            (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6,
            "{found:?}"
        );
    }
}

/// SPEC-0322, criteria 1 and 6.
#[test]
fn positions_are_web_mercator_within_half_a_turn_of_one() {
    let place = |about, latitude, longitude| {
        World { about }.place(Position::from_degrees(latitude, longitude).unwrap())
    };
    near(&[place(0.0, 0.0, 90.0)], &[[0.75, 0.5]]);
    near(&[place(0.0, 45.0, -90.0)], &[[0.25, 0.359_725]]);
    // About 179° east, 179° west is east of it.
    near(&[place(179.0, 0.0, -179.0)], &[[1.002_777_8, 0.5]]);
    near(&[place(-179.0, 0.0, 179.0)], &[[-0.002_777_8, 0.5]]);
}

/// SPEC-0322, criterion 1.
#[test]
fn levels_stop_where_a_cell_fits_one_tile() {
    // Just over a tile across at level 16 takes the level two above it.
    let tile = 1.0 / 65536.0;
    assert_eq!(levels(12_000, 0.0, [1.001 * tile, 0.0]), [16, 14]);
    assert_eq!(levels(12_000, 0.0, [tile, 0.0]), [16]);
    assert_eq!(levels(12_000, 0.0, [0.0, 4.0 * tile]), [16, 14]);
    // 63 tiles and one more each way are 4096, which is not too many.
    let most = 63.0 * tile;
    assert_eq!(levels(12_000, 0.0, [most, most]), [16, 14, 12, 10]);
    assert_eq!(levels(12_000, 0.0, [most * 1.01, most])[0], 15);
    // Wide and low: counted across and down.
    assert_eq!(levels(12_000, 0.0, [2047.0 * tile, tile])[0], 16);
    assert_eq!(levels(12_000, 0.0, [2047.0 * tile, 2.0 * tile])[0], 15);
    // A world that is all of one cell stops at level 0.
    assert_eq!(levels(100_000_000, 0.0, [1.0, 1.0]), [3, 1, 0]);
}

/// SPEC-0322, criterion 4.
#[test]
fn a_line_keeps_the_places_that_give_its_shape() {
    assert_eq!(away([5.0, 3.0], [1.0, 1.0], [9.0, 1.0]), 2.0);
    assert_eq!(away([13.0, 4.0], [1.0, 1.0], [9.0, 1.0]), 5.0);
    assert_eq!(away([4.0, 5.0], [1.0, 1.0], [1.0, 1.0]), 5.0);
    assert!((away([5.0, 5.0], [0.0, 0.0], [8.0, 6.0]) - 1.0).abs() < 1e-9);
    let bend = [[0.0, 0.0], [4.0, 0.25], [8.0, 0.0]];
    assert_eq!(simplified(&bend), [[0.0, 0.0], [8.0, 0.0]]);
    let bend = [[0.0, 0.0], [4.0, 0.3], [8.0, 0.0]];
    assert_eq!(simplified(&bend), bend);
    // A ring starts and ends at one place.
    let ring = [[0.0, 0.0], [9.0, 0.0], [9.0, 9.0], [0.0, 0.0]];
    assert_eq!(simplified(&ring), ring);
}

/// SPEC-0322, criterion 2.
#[test]
fn a_ring_is_cut_to_a_band() {
    let ring = [[0.0, 0.0], [10.0, 2.0], [10.0, 8.0], [0.0, 10.0]];
    near(
        &half(&ring, 0, 5.0, true),
        &[[5.0, 1.0], [10.0, 2.0], [10.0, 8.0], [5.0, 9.0]],
    );
    near(
        &half(&ring, 0, 5.0, false),
        &[[0.0, 0.0], [5.0, 1.0], [5.0, 9.0], [0.0, 10.0]],
    );
    let slant = [[1.0, 2.0], [7.0, 8.0], [1.0, 8.0]];
    near(
        &half(&slant, 1, 4.0, false),
        &[[1.0, 4.0], [1.0, 2.0], [3.0, 4.0]],
    );
    near(
        &band(&ring, 0, [2.0, 5.0]),
        &[[2.0, 0.4], [5.0, 1.0], [5.0, 9.0], [2.0, 9.6]],
    );
}

/// SPEC-0322, criterion 3.
#[test]
fn a_segment_is_cut_to_a_box() {
    let (low, high) = ([0.0, 0.0], [10.0, 10.0]);
    let cut = |a, b| within(a, b, low, high);
    assert_eq!(cut([-5.0, 5.0], [15.0, 5.0]), Some((0.25, 0.75)));
    assert_eq!(cut([15.0, 5.0], [-5.0, 5.0]), Some((0.25, 0.75)));
    assert_eq!(cut([5.0, -30.0], [5.0, 10.0]), Some((0.75, 1.0)));
    // Along a side is within; beside it is not.
    for side in [0.0, 10.0] {
        assert_eq!(cut([side, 2.0], [side, 8.0]), Some((0.0, 1.0)));
        assert_eq!(cut([2.0, side], [8.0, side]), Some((0.0, 1.0)));
    }
    assert_eq!(cut([-1.0, 2.0], [-1.0, 8.0]), None);
    assert_eq!(cut([2.0, 11.0], [8.0, 11.0]), None);
    // Touching a corner is no part of the box.
    assert_eq!(cut([-5.0, 5.0], [5.0, -5.0]), None);
    assert_eq!(reached(4000.0, 4100.0), 0..=1);
    assert_eq!(reached(4161.0, 8000.0), 1..=1);
    assert_eq!(reached(4159.0, 8129.0), 0..=2);
}

fn level(tiles: &mut BTreeMap<Address, Tile>) -> Level<'_> {
    Level { zoom: 4, tiles }
}

/// SPEC-0322, criteria 2 and 3.
#[test]
fn a_line_is_in_runs_with_their_distance() {
    let mut tiles = BTreeMap::new();
    // East into the next tile and far beyond, back in, and on into it.
    let places = [
        [100.0, 200.0],
        [100.0, 500.0],
        [5000.0, 500.0],
        [5000.0, 900.0],
        [100.0, 900.0],
        [300.0, 900.0],
    ];
    level(&mut tiles).line(3, &places);
    let at = |x| &tiles[&Address { zoom: 4, x, y: 0 }];
    let runs = |x: u32| -> Vec<(f32, Vec<Place>)> {
        let lines = at(x).lines.iter();
        lines
            .map(|line| (line.along, line.places.clone()))
            .collect()
    };
    assert_eq!(
        runs(0),
        [
            (0.0, vec![[100, 200], [100, 500], [4160, 500]]),
            // 300 down, 4900 east, 400 down and 840 of the way back.
            (6440.0, vec![[4160, 900], [100, 900], [300, 900]]),
        ]
    );
    // It comes in at the margin of the second tile, 3932 along, less than the corner.
    assert_eq!(
        runs(1),
        [(
            4232.0 - 0.0,
            vec![[-64, 500], [904, 500], [904, 900], [-64, 900]]
        )]
    );
    assert_eq!(tiles.len(), 2);
}

/// SPEC-0322, criterion 2.
#[test]
fn an_area_has_its_holes_where_they_are_in_a_tile() {
    let square = |west: f64, north: f64, side: f64| {
        vec![
            [west, north],
            [west + side, north],
            [west + side, north + side],
            [west, north + side],
        ]
    };
    let starts = std::cell::RefCell::new(Vec::new());
    let triangulate = |_: &[Place], holes: &[usize]| {
        starts.borrow_mut().push(holes.to_vec());
        vec![0, 1, 2]
    };
    let mut tiles = BTreeMap::new();
    let rings = [
        square(100.0, 100.0, 8000.0),
        square(200.0, 200.0, 100.0),
        square(6000.0, 200.0, 100.0),
    ];
    level(&mut tiles).area(0, &rings, &triangulate);
    // Four tiles; the two of the north hold one hole each.
    assert_eq!(tiles.len(), 4);
    let mut found = starts.take();
    found.sort();
    assert_eq!(found, [vec![], vec![], vec![4], vec![4]]);
    // A hole is no area where the outer ring has none.
    let mut tiles = BTreeMap::new();
    let rings = [
        vec![[0.0, 100.0], [9000.0, 100.0]],
        square(200.0, 200.0, 100.0),
    ];
    level(&mut tiles).area(0, &rings, &triangulate);
    assert!(tiles.is_empty());
}

/// SPEC-0322, criterion 5.
#[test]
fn a_ring_joins_its_edges() {
    let used = |edge, reversed| EdgeUse {
        edge,
        reversed,
        data_limit: false,
        masked: false,
    };
    let edges: BTreeMap<usize, Vec<At>> = [
        (0, vec![[0.0, 0.0], [1.0, 0.0]]),
        (1, vec![[1.0, 1.0], [1.0, 0.0]]),
        (2, vec![[1.0, 1.0], [0.0, 0.0]]),
    ]
    .into();
    let run = [used(0, false), used(1, true), used(2, false)];
    assert_eq!(ring(&run, &edges), [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]);
}
