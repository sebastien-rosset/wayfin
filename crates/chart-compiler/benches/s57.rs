//! SPEC-0185: the time to read the largest NOAA base cell, and all of them.

use std::path::{Path, PathBuf};

use chart_compiler::s57::read_cell;
use criterion::{Criterion, criterion_group, criterion_main};

fn cells(of: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(of) else {
        return;
    };
    for path in entries.filter_map(Result::ok).map(|entry| entry.path()) {
        if path.is_dir() {
            cells(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "000") {
            found.push(path);
        }
    }
}

fn read(criterion: &mut Criterion) {
    let mut paths = Vec::new();
    cells(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third-party-data/noaa"),
        &mut paths,
    );
    let all: Vec<Vec<u8>> = paths.iter().filter_map(|p| std::fs::read(p).ok()).collect();
    let Some(largest) = all.iter().max_by_key(|bytes| bytes.len()) else {
        return;
    };
    criterion.bench_function("s57 largest cell", |bencher| {
        bencher.iter(|| read_cell(largest, None, &[]));
    });
    let mut group = criterion.benchmark_group("s57");
    group.sample_size(10);
    group.bench_function("every cell", |bencher| {
        bencher.iter(|| {
            all.iter()
                .filter_map(|bytes| read_cell(bytes, None, &[]).ok())
                .count()
        });
    });
    group.finish();
}

criterion_group!(benches, read);
criterion_main!(benches);
