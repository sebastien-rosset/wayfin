//! SPEC-0201, criterion 7: the IHO S-101 test cells.

use std::path::{Path, PathBuf};

fn cells(folder: &Path, into: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            cells(&path, into);
        } else if path.extension().is_some_and(|e| e == "000") {
            into.push(path);
        }
    }
}

#[test]
fn every_iho_s101_test_cell_is_read() {
    let data =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third-party-data/iho/s101-test-datasets");
    let mut found = Vec::new();
    cells(&data, &mut found);
    found.sort();
    if found.is_empty() {
        eprintln!("skipped: no cells under {}", data.display());
        return;
    }
    assert_eq!(found.len(), 66);
    let mut features = 0;
    for path in &found {
        let bytes = std::fs::read(path).unwrap();
        let read = chart_compiler::s101::read_cell(&bytes, None, &[])
            .unwrap_or_else(|why| panic!("{}: {why:?}", path.display()));
        features += read.cell.features().len();
    }
    assert_eq!(features, 5805);
}
