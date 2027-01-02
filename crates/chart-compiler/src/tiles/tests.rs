//! SPEC-0322, criterion 2: the triangles cover the area and not its holes.

use chart::tiles::Place;

use super::triangles;

/// Twice the area of the triangles.
fn covered(corners: &[Place], triangles: &[u32]) -> i64 {
    triangles
        .as_chunks::<3>()
        .0
        .iter()
        .map(|&three| {
            let [a, b, c] = three.map(|at| corners[at as usize].map(i64::from));
            ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs()
        })
        .sum()
}

fn cover(corners: &[Place], holes: &[usize]) -> i64 {
    covered(
        corners,
        &triangles(&mut earcut::Earcut::new(), corners, holes),
    )
}

#[test]
fn a_hole_is_not_covered() {
    let corners = [
        [0, 0],
        [100, 0],
        [100, 100],
        [0, 100],
        [20, 20],
        [20, 60],
        [60, 60],
        [60, 20],
    ];
    assert_eq!(cover(&corners, &[4]), 2 * (10_000 - 1_600));
}

/// A cut to a tile leaves an area of two arms joined along the side of the tile, and a hole that
/// touches that side.
#[test]
fn rings_as_a_cut_leaves_them_are_covered() {
    let arms = [
        [0, 0],
        [100, 0],
        [100, 30],
        [0, 30],
        [0, 30],
        [0, 70],
        [0, 70],
        [100, 70],
        [100, 100],
        [0, 100],
    ];
    assert_eq!(cover(&arms, &[]), 2 * 6_000);
    let touching = [
        [0, 0],
        [100, 0],
        [100, 100],
        [0, 100],
        [0, 20],
        [0, 60],
        [40, 60],
        [40, 20],
    ];
    assert_eq!(cover(&touching, &[4]), 2 * (10_000 - 1_600));
}
