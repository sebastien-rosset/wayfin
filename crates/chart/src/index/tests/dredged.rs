//! SPEC-0204, criteria 4, 11 and 12: how much of a leg is over shallow water beside a channel.

use super::*;

/// A shallow sea with a dredged area in it, and the water that area has beside it.
fn with_channel(shape: Shape, beside: ChartValue<f64>) -> Index {
    build(&[
        covered("B"),
        sea("B", 3.0),
        thing("B", Class::DredgedArea, shape).values(|v| {
            v.depth_from = Value::Given(8.0);
            v.depth_beside = match beside {
                ChartValue::Given(depth) => Value::Given(depth),
                ChartValue::Absent => Value::Absent,
                ChartValue::Unknown => Value::Unknown,
            };
        }),
    ])
}

/// The metres of the leg, and how far north and east of its start it ends.
fn run(index: &Index, from: Position, to: Position) -> (f64, f64, f64) {
    let (a, b) = (index.flat.xy(from), index.flat.xy(to));
    let (east, north) = (b.x - a.x, b.y - a.y);
    (east.hypot(north), east.abs(), north.abs())
}

#[test]
fn only_dredged_areas_with_shallower_water_beside_them_are_preferred() {
    let channel = || square(0.0, 40.0, 100.0, 60.0);
    let index = with_channel(channel(), ChartValue::Given(3.0));
    assert!(index.has_dredged(3.1));
    assert!(!index.has_dredged(3.0), "as deep is not shallower");
    let unknown = with_channel(channel(), ChartValue::Unknown);
    assert!(!unknown.has_dredged(1_000.0));
    assert!(!build(&[covered("B"), sea("B", 2.0)]).has_dredged(1_000.0));
    // A channel that is not preferred is shallow water like any other where the sea is.
    let (from, to) = (at(20.0, 50.0), at(80.0, 50.0));
    let (length, ..) = run(&index, from, to);
    assert!(index.outside_dredged(from, to, 10.0, 3.1) < 0.01);
    assert!(index.outside_dredged(from, from, 10.0, 3.1).abs() < 1e-9);
    let off = index.outside_dredged(at(20.0, 80.0), at(80.0, 80.0), 10.0, 3.1);
    assert!((off - length).abs() < 1.0, "{off} {length}");
}

// SPEC-0204, criterion 11: open water counts nothing.
#[test]
fn water_that_is_not_shallow_counts_nothing() {
    let index = with_channel(square(0.0, 40.0, 100.0, 60.0), ChartValue::Given(3.0));
    let (from, to) = (at(20.0, 80.0), at(80.0, 80.0));
    assert!(index.outside_dredged(from, to, 10.0, 3.0).abs() < 1e-9);
}

#[test]
fn the_part_of_a_leg_outside_the_channel_is_counted() {
    let index = with_channel(square(10.0, 40.0, 90.0, 60.0), ChartValue::Given(3.0));
    // Along it, a tenth of the way before it and a tenth after it.
    let (from, to) = (at(0.0, 50.0), at(100.0, 50.0));
    let (length, ..) = run(&index, from, to);
    let outside = index.outside_dredged(from, to, 10.0, 4.0);
    assert!((outside - 0.2 * length).abs() < 1.0, "{outside} {length}");
    // Across it, half the way.
    let (from, to) = (at(50.0, 30.0), at(50.0, 70.0));
    let (length, ..) = run(&index, from, to);
    let outside = index.outside_dredged(from, to, 10.0, 4.0);
    assert!((outside - 0.5 * length).abs() < 1.0, "{outside} {length}");
}

#[test]
fn the_places_beside_a_leg_are_in_the_channel_too() {
    let index = with_channel(square(0.0, 40.0, 100.0, 60.0), ChartValue::Given(3.0));
    // About 5.6 m inside the north edge.
    let (from, to) = (at(20.0, 59.95), at(80.0, 59.95));
    let (length, ..) = run(&index, from, to);
    assert!(index.outside_dredged(from, to, 2.0, 4.0) < 0.01);
    let outside = index.outside_dredged(from, to, 10.0, 4.0);
    assert!((outside - length).abs() < 0.01, "{outside} {length}");
    // And inside the south edge.
    let (from, to) = (at(20.0, 40.05), at(80.0, 40.05));
    let (length, ..) = run(&index, from, to);
    assert!(index.outside_dredged(from, to, 2.0, 4.0) < 0.01);
    assert!((index.outside_dredged(from, to, 10.0, 4.0) - length).abs() < 0.01);
}

/// A leg that slants across a strip is inside it, with the places beside it, for less of its
/// length than the leg alone: by twice the distance beside times the cotangent of the slant.
#[test]
fn a_slanting_leg_counts_what_the_places_beside_it_leave() {
    let beside = 100.0;
    // Across a strip that runs east, and across one that runs north, each way of slanting.
    let strips = [
        (square(0.0, 40.0, 100.0, 60.0), [(30.0, 30.0), (70.0, 70.0)]),
        (square(0.0, 40.0, 100.0, 60.0), [(70.0, 30.0), (30.0, 70.0)]),
        (square(40.0, 0.0, 60.0, 100.0), [(30.0, 30.0), (70.0, 70.0)]),
        (square(40.0, 0.0, 60.0, 100.0), [(30.0, 70.0), (70.0, 30.0)]),
    ];
    for (case, (strip, [from, to])) in strips.into_iter().enumerate() {
        let index = with_channel(strip, ChartValue::Given(3.0));
        let (from, to) = (at(from.0, from.1), at(to.0, to.1));
        let (length, east, north) = run(&index, from, to);
        // The strip is half the leg: its width is across `north` or `east`.
        let (along, across) = if case < 2 {
            (east, north)
        } else {
            (north, east)
        };
        let inside = 0.5 * length - 2.0 * beside * along / across;
        let outside = index.outside_dredged(from, to, beside, 4.0);
        assert!(
            (outside - (length - inside)).abs() < 2.0,
            "{case}: {outside} {length} {inside}"
        );
    }
}

// SPEC-0204, criterion 4: a depth area is a bank where it reaches near a dredged area.
#[test]
fn a_depth_area_far_from_every_channel_is_not_one_of_its_banks() {
    let channel = || {
        thing("B", Class::DredgedArea, square(0.0, 0.0, 20.0, 20.0)).values(|v| {
            v.depth_from = Value::Given(8.0);
            v.depth_beside = Value::Given(3.0);
        })
    };
    // About 1.1 km north or 0.7 km east of the channel is past 500 m; a hundredth of that is not.
    for (west, south, near) in [
        (0.0, 30.0, false),
        (30.0, 0.0, false),
        (0.0, 20.1, true),
        (20.1, 0.0, true),
    ] {
        let shallow = thing(
            "B",
            Class::DepthArea,
            square(west, south, west + 40.0, south + 40.0),
        )
        .depth(3.0);
        let index = build(&[covered("B"), channel(), shallow]);
        let (from, to) = (at(west + 5.0, south + 20.0), at(west + 35.0, south + 20.0));
        let (length, ..) = run(&index, from, to);
        let counted = index.outside_dredged(from, to, 10.0, 4.0);
        let expected = if near { length } else { 0.0 };
        assert!((counted - expected).abs() < 1.0, "{west} {south} {counted}");
    }
}
