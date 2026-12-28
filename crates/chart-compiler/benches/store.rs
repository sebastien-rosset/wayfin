//! SPEC-0187: the time to compile an exchange set, and to find what is in a box.

use std::path::{Path, PathBuf};

use chart_compiler::compile::compile;
use criterion::{Criterion, criterion_group, criterion_main};
use database::chart::Charts;
use engine_api::Area;

fn exchange_sets() -> Vec<PathBuf> {
    let noaa = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third-party-data/noaa");
    let mut sets: Vec<PathBuf> = ["enc-ca", "enc-wa"]
        .iter()
        .filter_map(|area| std::fs::read_dir(noaa.join(area)).ok())
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path().join("ENC_ROOT"))
        .filter(|root| root.is_dir())
        .collect();
    sets.sort();
    sets
}

fn store(criterion: &mut Criterion) {
    let data = std::env::temp_dir().join(format!("bench-charts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    if std::fs::create_dir(&data).is_err() {
        return;
    }
    let sets = exchange_sets();
    let mut group = criterion.benchmark_group("chart store");
    group.sample_size(10);
    group.bench_function("compile every cell", |bencher| {
        bencher.iter(|| {
            sets.iter()
                .filter_map(|set| compile(set, &data).ok())
                .count()
        });
    });
    let Ok(charts) = Charts::open(&data) else {
        return;
    };
    // Off Seattle.
    for (name, half) in [
        ("at a point", 0.0),
        ("1 NM box", 1.0 / 120.0),
        ("10 NM box", 1.0 / 12.0),
    ] {
        let (latitude, longitude) = (47.6, -122.4);
        let area = Area {
            south: latitude - half,
            north: latitude + half,
            west: longitude - half,
            east: longitude + half,
        };
        group.bench_function(name, |bencher| bencher.iter(|| charts.find(&area, None)));
    }
    group.finish();
    let _ = std::fs::remove_dir_all(&data);
}

criterion_group!(benches, store);
criterion_main!(benches);
