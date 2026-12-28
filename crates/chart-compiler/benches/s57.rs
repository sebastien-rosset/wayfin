//! SPEC-0185 and SPEC-0186: the time to read the largest NOAA base cell, all of them, and all of
//! them with their updates.

use std::path::{Path, PathBuf};

use chart_compiler::s57::{Update, read_cell};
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

/// A base cell and its update files, numbered.
type Updated<'a> = (&'a Vec<u8>, Vec<(u32, Vec<u8>)>);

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
    // Each cell beside its update files, in their order.
    let with_updates: Vec<Updated<'_>> = paths
        .iter()
        .zip(&all)
        .map(|(path, base)| {
            let updates = (1..1000_u32)
                .map_while(|number| {
                    let bytes = std::fs::read(path.with_extension(format!("{number:03}"))).ok()?;
                    Some((number, bytes))
                })
                .collect();
            (base, updates)
        })
        .collect();
    group.bench_function("every cell with its updates", |bencher| {
        bencher.iter(|| {
            with_updates
                .iter()
                .filter_map(|(base, files)| {
                    let updates: Vec<Update<'_>> = files
                        .iter()
                        .map(|(number, bytes)| Update {
                            number: *number,
                            bytes: Some(bytes),
                            checksum: None,
                        })
                        .collect();
                    read_cell(base, None, &updates).ok()
                })
                .count()
        });
    });
    group.finish();
}

criterion_group!(benches, read);
criterion_main!(benches);
