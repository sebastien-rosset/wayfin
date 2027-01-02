//! SPEC-0360, criteria 1 to 5: the map of a turned rectangle.

use super::*;

fn offsets(map: &Map) -> Vec<i32> {
    let mut found: Vec<i32> = map.labels.iter().map(|l| l.offset / 3600).collect();
    found.sort_unstable();
    found.dedup();
    found
}

/// A square standing on a corner, `half` degrees from its middle to each corner.
fn diamond(longitude: f64, latitude: f64, half: f64) -> [Position; 4] {
    [
        at(latitude, longitude - half),
        at(latitude + half, longitude),
        at(latitude, longitude + half),
        at(latitude - half, longitude),
    ]
}

// SPEC-0360, criteria 1 to 4.
#[test]
fn labels_are_within_what_is_seen() {
    let world = world(1.0);
    // The box around it reaches into Land C (north of A) and Land B only in its corners.
    let corners = diamond(6.0, 7.0, 4.5);
    let map = world.map_within(&corners, 0).unwrap();
    for label in &map.labels {
        let (x, y) = (label.at.longitude_degrees(), label.at.latitude_degrees());
        assert!((x - 6.0).abs() + (y - 7.0).abs() < 4.6, "{label:?}");
    }
    let boxed = world.map(&bounds(2.5, 11.5, 1.5, 10.5), 0).unwrap();
    assert_eq!(map.lines, boxed.lines);
    assert_eq!(map.sea, boxed.sea);
}

// SPEC-0360, criterion 3.
#[test]
fn a_sliver_has_a_label_and_an_unseen_corner_none() {
    let world = world(1.0);
    // Its eastern tip reaches 0.8 degrees into Land B: two of the places looked at.
    let map = world.map_within(&diamond(6.0, 5.0, 4.8), 0).unwrap();
    assert_eq!(offsets(&map), [1, 2]);
    // The box reaches into Land B, the diamond does not.
    let map = world.map_within(&diamond(6.0, 7.0, 4.0), 0).unwrap();
    assert_eq!(offsets(&map), [1]);
}

// SPEC-0360, criteria 1 and 4: across the date line.
#[test]
fn a_view_across_the_date_line_is_one_shape() {
    let world = world(1.0);
    let map = world.map_within(&diamond(180.0, 0.0, 8.0), 0).unwrap();
    assert_eq!(offsets(&map), [-12, 12]);
    for label in &map.labels {
        assert!(label.at.longitude_degrees().abs() > 172.0, "{label:?}");
    }
}

// SPEC-0360, criterion 5.
#[test]
fn a_shape_that_is_not_convex_is_refused() {
    let world = world(1.0);
    let crossed = [at(0.0, 0.0), at(5.0, 5.0), at(0.0, 5.0), at(5.0, 0.0)];
    let flat = [at(0.0, 0.0), at(0.0, 1.0), at(0.0, 2.0), at(0.0, 3.0)];
    for corners in [crossed, flat] {
        assert_eq!(world.map_within(&corners, 0), Err(MapError::Bounds));
    }
}
