//! SPEC-0201, criterion 7, and SPEC-0208, criterion 7: the IHO S-101 test cells and sets.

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

#[test]
fn the_iho_exchange_sets_are_compiled_and_queried() {
    let exports = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../third-party-data/iho/s101-test-datasets/exports");
    if !exports.is_dir() {
        eprintln!("skipped: no exchange sets under {}", exports.display());
        return;
    }
    for (number, set) in ["1.0/IHO_V10", "2.0/IHO_V12"].iter().enumerate() {
        let data = std::env::temp_dir().join(format!("s101-set-{}-{number}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data).unwrap();
        let report =
            chart_compiler::compile::compile(&exports.join(set).join("S100_ROOT"), &data).unwrap();
        // Every dataset the catalogue lists is added and can be asked about.
        let listed = [15, 19][number];
        assert_eq!(report.cells.len(), listed, "{set}");
        assert!(!report.failed(), "{set}: {report:?}");
        let charts = database::chart::Charts::open(&data).unwrap();
        for cell in &report.cells {
            assert!(
                charts.header(&cell.name).unwrap().is_some(),
                "{}",
                cell.name
            );
        }
        let _ = std::fs::remove_dir_all(&data);
    }
}
