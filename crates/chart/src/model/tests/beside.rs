//! SPEC-0204, criteria 1 and 10: what a dredged area is beside.

use super::*;

/// Three squares side by side, each an area of the class and charted depth given.
fn row(areas: [(Class, Option<f64>); 3]) -> Cell {
    let nodes = (0..8)
        .map(|n| node(f64::from(n / 4), f64::from(n % 4)))
        .collect();
    // Along the south, along the north, then from south to north.
    let edges = [(0, 1), (1, 2), (2, 3), (4, 5), (5, 6), (6, 7)]
        .into_iter()
        .chain((0..4).map(|n| (n, n + 4)))
        .map(|(start, end)| edge(start, end, &[]))
        .collect();
    let features = areas
        .into_iter()
        .zip(0_u32..)
        .zip(0_usize..)
        .map(|(((class, depth), number), square)| {
            let outer = vec![
                along(square, false),
                along(7 + square, false),
                along(3 + square, true),
                along(6 + square, true),
            ];
            let mut one = feature(
                number + 1,
                Geometry::Area {
                    outer,
                    holes: Vec::new(),
                },
            );
            one.class = class;
            one.values.depth_from = depth.map_or(Value::Absent, Value::Given);
            one
        })
        .collect();
    Cell::new(header(), nodes, edges, Vec::new(), features).unwrap()
}

const DEPTH: Class = Class::DepthArea;
const DREDGED: Class = Class::DredgedArea;

#[test]
fn a_dredged_area_has_the_shallowest_depth_area_beside_it() {
    for (left, right) in [(3.0, 5.0), (5.0, 3.0)] {
        let cell = row([(DEPTH, Some(left)), (DREDGED, None), (DEPTH, Some(right))]);
        assert_eq!(cell.water_beside(), [None, Some(3.0), None]);
        assert_eq!(cell.depths_taken(), [None, Some(3.0), None]);
    }
    // Also where its own depth is charted, and then none is taken for it.
    let cell = row([(DEPTH, Some(3.0)), (DREDGED, Some(8.0)), (DEPTH, None)]);
    assert_eq!(cell.water_beside(), [None, Some(3.0), None]);
    assert_eq!(cell.depths_taken(), [None, None, None]);
}

#[test]
fn a_dredged_neighbour_gives_a_depth_and_is_not_water_beside() {
    let cell = row([(DEPTH, Some(5.0)), (DREDGED, None), (DREDGED, Some(2.0))]);
    assert_eq!(cell.depths_taken(), [None, Some(2.0), None]);
    // The third adjoins no depth area.
    assert_eq!(cell.water_beside(), [None, Some(5.0), None]);
}

#[test]
fn land_and_areas_of_no_depth_give_none() {
    let cell = row([(Class::Land, Some(1.0)), (DREDGED, None), (DEPTH, None)]);
    assert_eq!(cell.water_beside(), [None, None, None]);
    assert_eq!(cell.depths_taken(), [None, None, None]);
}
