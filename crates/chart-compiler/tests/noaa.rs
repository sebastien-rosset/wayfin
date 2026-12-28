//! SPEC-0185, criterion 10: every base cell of the NOAA snapshot is read with its checksum.
//!
//! The figures are those of the snapshot fetched on 2026-12-21; a new snapshot updates them.

// Helpers of a test file are not inside a test function, where `unwrap` is allowed.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use chart_compiler::s57::{MAX_BYTES, read_catalogue, read_cell};

fn folders(of: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(of)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_dir())
        .collect();
    found.sort();
    found
}

#[test]
fn every_noaa_base_cell_is_read() {
    let noaa = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third-party-data/noaa");
    let (mut cells, mut features, mut soundings) = (0, 0, 0);
    let mut refused = Vec::new();
    let mut warnings = Vec::new();
    for area in ["enc-ca", "enc-wa"] {
        for cell in folders(&noaa.join(area)) {
            let root = cell.join("ENC_ROOT");
            let catalogue =
                read_catalogue(&std::fs::read(root.join("CATALOG.031")).unwrap()).unwrap();
            for entry in catalogue.iter().filter(|e| e.file.ends_with(".000")) {
                let bytes = std::fs::read(root.join(entry.file.replace('\\', "/"))).unwrap();
                assert!(bytes.len() < MAX_BYTES);
                let checksum = entry.checksum.expect("a checksum for every cell");
                match read_cell(&bytes, Some(checksum), &[]) {
                    Ok(read) => {
                        cells += 1;
                        features += read.cell.features().len();
                        soundings += read
                            .cell
                            .sounding_groups()
                            .iter()
                            .map(|group| group.soundings.len())
                            .sum::<usize>();
                        warnings.extend(read.warnings.iter().map(|w| (entry.file.clone(), *w)));
                    }
                    Err(why) => refused.push((entry.file.clone(), why)),
                }
            }
        }
    }
    assert_eq!(refused, []);
    assert_eq!((cells, features, soundings), (183, 143_270, 93_146));
    assert_eq!(warnings, []);
}
