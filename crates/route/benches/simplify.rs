//! Time taken to simplify tracks and routes (SPEC-0172). No budget; the numbers are reported.

use criterion::{Criterion, criterion_group, criterion_main};
use geodesy::Position;
use route::simplify::{LegMethod, Line, Point, limit, rank, simplify};

/// A beating track: a tack every `length` points, a point every 90 m, a few metres of noise.
fn beating(count: u32, length: u32) -> Vec<Point> {
    let (mut north, mut east) = (0.0f64, 0.0f64);
    (0..count)
        .filter_map(|i| {
            let side = if (i / length).is_multiple_of(2) {
                1.0
            } else {
                -1.0
            };
            north += 64.0;
            east += 64.0 * side;
            let noise = f64::from(i * 7919 % 7) - 3.0;
            Some(Point {
                position: Position::from_degrees(
                    40.0 + (north + noise) / 111_035.0,
                    -70.0 + (east - noise) / 85_394.0,
                )
                .ok()?,
                time: None,
            })
        })
        .collect()
}

/// A computed ocean route: a point every half degree of longitude, weaving.
fn ocean(count: u32) -> Vec<Point> {
    (0..count)
        .filter_map(|i| {
            let i = f64::from(i);
            Some(Point {
                position: Position::from_degrees(35.0 + (i / 9.0).sin(), -60.0 + i * 0.2).ok()?,
                time: None,
            })
        })
        .collect()
}

fn bench(c: &mut Criterion) {
    let track = beating(2000, 30);
    let line = Line {
        points: &track,
        legs: None,
    };
    let chunk = Line {
        points: &track[..64],
        legs: None,
    };
    c.bench_function("rank a chunk of 64", |b| b.iter(|| rank(&chunk, &[])));
    c.bench_function("rank a track of 2000", |b| b.iter(|| rank(&line, &[])));
    c.bench_function("simplify a track of 2000 to 25 m", |b| {
        b.iter(|| simplify(&line, 25.0, &[], &[], &mut |_, _| true));
    });
    let route = ocean(200);
    let legs = vec![LegMethod::GreatCircle; 199];
    let line = Line {
        points: &route,
        legs: Some(&legs),
    };
    c.bench_function("simplify an ocean route of 200 to 1 NM", |b| {
        b.iter(|| simplify(&line, 1852.0, &[], &[], &mut |_, _| true));
    });
    c.bench_function("limit an ocean route of 200 to 20 points", |b| {
        b.iter(|| limit(&line, 20, &[], &[], &mut |_, _| true));
    });
    let route = ocean(400);
    let legs = vec![LegMethod::GreatCircle; 399];
    let line = Line {
        points: &route,
        legs: Some(&legs),
    };
    c.bench_function("simplify an ocean route of 400 to 1 NM", |b| {
        b.iter(|| simplify(&line, 1852.0, &[], &[], &mut |_, _| true));
    });
    let line = Line {
        points: &track[..1000],
        legs: None,
    };
    c.bench_function("limit a track of 1000 to 20 points", |b| {
        b.iter(|| limit(&line, 20, &[], &[], &mut |_, _| true));
    });
}

criterion_group! {
    name = benches;
    config = Criterion::default().sample_size(10);
    targets = bench
}
criterion_main!(benches);
