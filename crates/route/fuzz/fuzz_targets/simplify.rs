//! Fuzzes the simplification of lines (SPEC-0172, criterion 9): any line of valid positions and
//! times ends without a panic, and keeps its ends.

#![no_main]

use geodesy::Position;
use libfuzzer_sys::fuzz_target;
use route::simplify::{Line, Point, limit, rank, simplify};

fuzz_target!(|data: &[u8]| {
    let Some((head, rest)) = data.split_first_chunk::<10>() else {
        return;
    };
    let tolerance = f64::from_le_bytes([
        head[0], head[1], head[2], head[3], head[4], head[5], head[6], head[7],
    ]);
    let count = usize::from(head[8]);
    let is_route = head[9] & 1 == 1;
    // Twelve points at most: a great circle leg takes many steps to cut into pieces.
    let points: Vec<Point> = rest
        .chunks_exact(17)
        .take(12)
        .filter_map(|c| {
            let latitude = f64::from(i32::from_le_bytes([c[0], c[1], c[2], c[3]]));
            let longitude = f64::from(i32::from_le_bytes([c[4], c[5], c[6], c[7]]));
            let time = i64::from_le_bytes([c[8], c[9], c[10], c[11], c[12], c[13], c[14], c[15]]);
            Some(Point {
                position: Position::from_degrees(
                    latitude / f64::from(i32::MAX) * 90.0,
                    longitude / f64::from(i32::MAX) * 180.0,
                )
                .ok()?,
                time: (c[16] & 1 == 1).then_some(time),
            })
        })
        .collect();
    let methods: Vec<_> = rest
        .iter()
        .take(points.len())
        .map(|&b| {
            if b & 1 == 0 {
                route::simplify::LegMethod::Rhumb
            } else {
                route::simplify::LegMethod::GreatCircle
            }
        })
        .collect();
    let line = Line {
        points: &points,
        legs: is_route.then_some(methods.as_slice()),
    };
    let marks: Vec<Position> = points.iter().step_by(3).map(|p| p.position).collect();
    let keep = [usize::from(head[8] >> 4)];
    assert_eq!(rank(&line, &keep).len(), points.len());
    let kept = simplify(&line, tolerance, &keep, &marks, &mut |a, b| (a ^ b) != 3);
    assert_eq!(kept.first().copied(), (!points.is_empty()).then_some(0));
    assert_eq!(kept.last().copied(), points.len().checked_sub(1));
    if let Some((kept, _)) = limit(&line, count, &keep, &marks, &mut |_, _| true) {
        assert!(kept.len() <= count);
    }
});
