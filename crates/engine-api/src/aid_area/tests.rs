//! SPEC-0184, criteria 5 to 9.
#![allow(clippy::unwrap_used)]

use super::*;

fn at(latitude: f64, longitude: f64) -> Position {
    Position::from_degrees(latitude, longitude).unwrap()
}

fn part(extent: Extent, position: Position) -> ExtentPart {
    ExtentPart {
        extent,
        position: Some(position),
    }
}

fn shapes(parts: &[ExtentPart]) -> Vec<AidArea> {
    areas(&parts.iter().collect::<Vec<_>>())
}

fn line_part(kind: AidLine, degrees: f64, length: f64) -> ExtentPart {
    part(
        Extent::Line {
            kind,
            bearing: Angle::from_degrees(degrees),
            length: Some(length),
        },
        at(50.0, -4.0),
    )
}

fn corner(number: u16, lines: u16) -> ExtentPart {
    let (latitude, longitude) = match number {
        1 => (50.0, -4.0),
        2 => (50.1, -4.0),
        3 => (50.1, -3.9),
        _ => (50.0, -3.9),
    };
    part(
        Extent::PolygonCorner { number, lines },
        at(latitude, longitude),
    )
}

fn metres(a: Position, b: Position) -> f64 {
    geodesic::inverse(a, b).distance.metres()
}

#[test]
fn circles_say_what_they_are_from() {
    let p = at(50.0, -4.0);
    let parts = [
        part(
            Extent::Structure {
                radius: Some(10.0),
                height: None,
            },
            p,
        ),
        part(Extent::SwingCircle { radius: Some(20.0) }, p),
        part(Extent::Circle { radius: Some(30.0) }, p),
        part(Extent::Circle { radius: None }, p),
    ];
    let got: Vec<_> = shapes(&parts)
        .into_iter()
        .map(|a| match a.shape {
            AidShape::Circle { radius, .. } => (a.part, radius),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        got,
        [
            (AidAreaPart::Structure, 10.0),
            (AidAreaPart::SwingCircle, 20.0),
            (AidAreaPart::Circle, 30.0)
        ]
    );
}

#[test]
fn lines_run_from_or_through_their_position() {
    let p = at(50.0, -4.0);
    for (kind, from_start, part_kind) in [
        (AidLine::FromPosition, 0.0, AidAreaPart::LineFromPosition),
        (
            AidLine::ThroughPosition,
            500.0,
            AidAreaPart::LineThroughPosition,
        ),
    ] {
        let area = shapes(&[line_part(kind, 90.0, 1000.0)]).remove(0);
        assert_eq!(area.part, part_kind);
        let AidShape::Line { points, complete } = area.shape else {
            panic!("a line");
        };
        assert!(complete);
        assert!((metres(points[0], points[1]) - 1000.0).abs() < 0.01);
        assert!((metres(p, points[0]) - from_start).abs() < 0.01);
    }
}

#[test]
fn a_sector_sweeps_clockwise_from_its_side() {
    let parts = [
        line_part(AidLine::FromPosition, 100.0, 900.0),
        line_part(AidLine::SectorSide, 10.0, 1000.0),
    ];
    let areas = shapes(&parts);
    assert_eq!(areas.len(), 1);
    let AidShape::Sector {
        radius, from, to, ..
    } = areas[0].shape
    else {
        panic!("{areas:?}");
    };
    assert_eq!(radius, 1000.0);
    let swept = (to.degrees() - from.degrees()).rem_euclid(360.0);
    assert!((swept - 90.0).abs() < 1e-9, "{swept}");
}

#[test]
fn a_through_line_and_a_side_are_a_quadrilateral() {
    let parts = [
        line_part(AidLine::ThroughPosition, 90.0, 2000.0),
        line_part(AidLine::QuadrilateralSide, 0.0, 1000.0),
    ];
    let areas = shapes(&parts);
    assert_eq!(areas.len(), 1);
    assert_eq!(areas[0].part, AidAreaPart::Quadrilateral);
    let AidShape::Ring { points } = &areas[0].shape else {
        panic!("{areas:?}");
    };
    assert_eq!(points.len(), 4);
    // Neighbours are never the two ends of one line.
    for pair in points.windows(2) {
        assert!(metres(pair[0], pair[1]) < 1500.0);
    }
}

#[test]
fn corners_in_any_order_make_the_same_ring() {
    let ring = |order: [u16; 4]| shapes(&order.map(|n| corner(n, 4)));
    let first = ring([1, 2, 3, 0]);
    assert!(matches!(&first[0].shape, AidShape::Ring { points } if points.len() == 4));
    assert_eq!(ring([0, 3, 1, 2]), first);
}

#[test]
fn a_missing_corner_leaves_an_open_line() {
    for held in [&[1, 2, 3][..], &[1, 3, 0], &[1, 2, 0], &[2, 3, 0]] {
        let parts: Vec<_> = held.iter().map(|&n| corner(n, 4)).collect();
        let areas = shapes(&parts);
        assert!(
            matches!(
                &areas[0].shape,
                AidShape::Line {
                    complete: false,
                    ..
                }
            ),
            "{held:?}: {areas:?}"
        );
    }
}

#[test]
fn any_parts_give_finite_shapes_and_no_panic() {
    // A fixed sequence, so that a failure repeats.
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = move |modulus: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % modulus
    };
    let lengths = [None, Some(0.0), Some(1e9), Some(f64::NAN), Some(-1.0)];
    for _ in 0..2000 {
        let parts: Vec<ExtentPart> = (0..next(8))
            .map(|_| {
                let position =
                    (next(5) > 0).then(|| at(next(181) as f64 - 90.0, next(361) as f64 - 180.0));
                let value = lengths[next(5) as usize];
                let kinds = [
                    AidLine::FromPosition,
                    AidLine::SectorSide,
                    AidLine::ThroughPosition,
                    AidLine::QuadrilateralSide,
                ];
                let extent = match next(4) {
                    0 => Extent::Circle { radius: value },
                    1 => Extent::PolygonCorner {
                        number: next(10) as u16,
                        lines: next(10) as u16,
                    },
                    _ => Extent::Line {
                        kind: kinds[next(4) as usize],
                        bearing: Angle::from_degrees(next(720) as f64),
                        length: value,
                    },
                };
                ExtentPart { extent, position }
            })
            .collect();
        for area in shapes(&parts) {
            let finite = match area.shape {
                AidShape::Circle { radius, .. } | AidShape::Sector { radius, .. } => {
                    radius.is_finite()
                }
                AidShape::Ring { points } | AidShape::Line { points, .. } => points
                    .iter()
                    .all(|p| p.latitude_degrees().is_finite() && p.longitude_degrees().is_finite()),
            };
            assert!(finite, "{parts:?}");
        }
    }
}

#[test]
fn a_ring_takes_three_points_and_a_line_two() {
    let line_of = |corners: &[ExtentPart]| match &shapes(corners)[..] {
        [
            AidArea {
                shape: AidShape::Line { points, complete },
                ..
            },
        ] => (points.len(), *complete),
        other => panic!("{other:?}"),
    };
    assert_eq!(line_of(&[corner(1, 2), corner(2, 2)]), (2, false));
    assert_eq!(line_of(&[corner(1, 1), corner(0, 1)]), (2, false));
    assert!(shapes(&[corner(1, 3)]).is_empty());
}

#[test]
fn a_radius_of_nothing_is_still_a_circle() {
    let none = Extent::Circle { radius: Some(0.0) };
    assert_eq!(shapes(&[part(none, at(50.0, -4.0))]).len(), 1);
}

#[test]
fn a_side_without_its_line_is_drawn_as_a_line() {
    let p = at(50.0, -4.0);
    for (kind, from_start) in [
        (AidLine::SectorSide, 0.0),
        (AidLine::QuadrilateralSide, 500.0),
    ] {
        let area = shapes(&[line_part(kind, 90.0, 1000.0)]).remove(0);
        assert_eq!(area.part, AidAreaPart::Side);
        let AidShape::Line { points, .. } = area.shape else {
            panic!("a line");
        };
        assert!((metres(p, points[0]) - from_start).abs() < 0.01);
    }
}
