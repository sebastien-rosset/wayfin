//! The places of a lattice (SPEC-0284, criteria 1, 2 and 5).

use super::places;

const BOX: ((f64, f64), (f64, f64)) = ((0.0, 0.0), (20.0, 20.0));

fn sorted(found: Option<Vec<(f64, f64)>>) -> Vec<(f64, f64)> {
    let mut found = found.unwrap();
    found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    found
}

/// SPEC-0284, criteria 1 and 2.
#[test]
fn a_slanted_lattice_gives_every_place_in_the_box() {
    // Sums of (10, 0) and (5, 10) from (1, 2).
    let found = places((1.0, 2.0), ((10.0, 0.0), (5.0, 10.0)), BOX, 100);
    assert_eq!(
        sorted(found),
        [(1.0, 2.0), (6.0, 12.0), (11.0, 2.0), (16.0, 12.0)]
    );
    // The same lattice with its vectors the other way round, and one that slants both.
    let other = places((1.0, 2.0), ((5.0, 10.0), (10.0, 0.0)), BOX, 100);
    assert_eq!(sorted(other).len(), 4);
    let both = places((0.0, 0.0), ((10.0, 5.0), (-5.0, 10.0)), BOX, 100);
    assert_eq!(
        sorted(both),
        [
            (0.0, 0.0),
            (5.0, 15.0),
            (10.0, 5.0),
            (15.0, 20.0),
            (20.0, 10.0)
        ]
    );
}

/// SPEC-0284, criterion 5.
#[test]
fn a_lattice_too_fine_or_of_too_many_places_is_refused() {
    let square = |side: f64| ((side, 0.0), (0.0, side));
    assert!(places((0.0, 0.0), square(3.9), BOX, 100).is_none());
    assert!(places((0.0, 0.0), square(4.0), BOX, 100).is_some());
    assert!(places((0.0, 0.0), ((4.0, 4.0), (4.0, 4.0)), BOX, 100).is_none());
    // Nine places.
    assert!(places((0.0, 0.0), square(10.0), BOX, 9).is_some());
    assert!(places((0.0, 0.0), square(10.0), BOX, 8).is_none());
    let far = ((0.0, 0.0), (1.0e12, 1.0e12));
    assert!(places((0.0, 0.0), square(4.0), far, 100).is_none());
    let nowhere = ((f64::NAN, 0.0), (20.0, 20.0));
    assert!(places((0.0, 0.0), square(4.0), nowhere, 100).is_none_or(|found| found.is_empty()));
}
