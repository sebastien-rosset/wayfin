//! Benchmarks for SPEC-0004: the cost of the inverse, direct, cross-track and point-to-leg
//! functions. Run with `cargo bench -p geodesy`. There is no budget yet (the spec says routing sets
//! one from the first measurements on target hardware); these record the cost so that a
//! regression is visible.
//!
//! Inputs are fixed and typical: legs of tens to hundreds of kilometres at mid latitudes, and
//! positions a few kilometres off the leg, plus one polar leg for the case that takes the
//! slower search path.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use geodesy::{Angle, Distance, Leg, Position, geodesic, rhumb_line};

#[allow(
    clippy::panic,
    reason = "a benchmark helper reports bad fixed input by panicking"
)]
fn pos(lat: f64, lon: f64) -> Position {
    match Position::from_degrees(lat, lon) {
        Ok(p) => p,
        Err(e) => panic!("benchmark position ({lat}, {lon}) is invalid: {e:?}"),
    }
}

fn bench(c: &mut Criterion) {
    // Brisbane to Drakes Bay, about 55 km, and a trans-Pacific leg.
    let short = (pos(37.6805, -122.4), pos(38.0, -123.0));
    let long = (pos(37.8, -122.5), pos(35.7, 139.7));
    let off_leg = pos(37.85, -122.7);
    let polar = (pos(85.0, 10.0), pos(88.0, 100.0));
    let near_pole = pos(86.5, 40.0);

    let mut g = c.benchmark_group("geodesic");
    g.bench_function("inverse short", |b| {
        b.iter(|| geodesic::inverse(black_box(short.0), black_box(short.1)))
    });
    g.bench_function("inverse long", |b| {
        b.iter(|| geodesic::inverse(black_box(long.0), black_box(long.1)))
    });
    g.bench_function("direct 100 km", |b| {
        b.iter(|| {
            geodesic::direct(
                black_box(short.0),
                black_box(Angle::from_degrees(300.0)),
                black_box(Distance::from_metres(100_000.0)),
            )
        })
    });
    g.finish();

    let mut r = c.benchmark_group("rhumb_line");
    r.bench_function("inverse short", |b| {
        b.iter(|| rhumb_line::inverse(black_box(short.0), black_box(short.1)))
    });
    r.bench_function("inverse long", |b| {
        b.iter(|| rhumb_line::inverse(black_box(long.0), black_box(long.1)))
    });
    r.bench_function("direct 100 km", |b| {
        b.iter(|| {
            rhumb_line::direct(
                black_box(short.0),
                black_box(Angle::from_degrees(300.0)),
                black_box(Distance::from_metres(100_000.0)),
            )
        })
    });
    r.finish();

    let mut l = c.benchmark_group("leg");
    let geodesic_leg = Leg::geodesic(short.0, short.1);
    let rhumb_leg = Leg::rhumb_line(short.0, short.1);
    let polar_leg = Leg::rhumb_line(polar.0, polar.1);
    l.bench_function("geodesic cross_track", |b| {
        b.iter(|| geodesic_leg.cross_track(black_box(off_leg)))
    });
    l.bench_function("rhumb cross_track", |b| {
        b.iter(|| rhumb_leg.cross_track(black_box(off_leg)))
    });
    l.bench_function("geodesic along_track", |b| {
        b.iter(|| geodesic_leg.along_track(black_box(off_leg)))
    });
    l.bench_function("geodesic offsets", |b| {
        b.iter(|| geodesic_leg.offsets(black_box(off_leg)))
    });
    l.bench_function("rhumb offsets", |b| {
        b.iter(|| rhumb_leg.offsets(black_box(off_leg)))
    });
    l.bench_function("geodesic distance_to", |b| {
        b.iter(|| geodesic_leg.distance_to(black_box(off_leg)))
    });
    l.bench_function("rhumb distance_to", |b| {
        b.iter(|| rhumb_leg.distance_to(black_box(off_leg)))
    });
    l.bench_function("polar rhumb distance_to (search path)", |b| {
        b.iter(|| polar_leg.distance_to(black_box(near_pole)))
    });
    l.finish();
}

// SPEC-0304: the longest span of a request, for one height.
fn sun(c: &mut Criterion) {
    let at = pos(47.6, -122.33);
    let from = 1_798_761_600_000;
    c.bench_function("sun crossings 366 days", |b| {
        b.iter(|| {
            geodesy::sun::crossings(
                black_box(at),
                from,
                from + 366 * 86_400_000,
                Angle::from_degrees(-0.833),
            )
        })
    });
}

criterion_group!(benches, bench, sun);
criterion_main!(benches);
