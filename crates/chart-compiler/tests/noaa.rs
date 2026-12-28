//! SPEC-0185, criterion 10: every base cell of the NOAA snapshot is read with its checksum.
//!
//! SPEC-0186, criterion 10: and with its updates, none is behind or refused.
//!
//! The figures are those of the snapshot fetched on 2026-12-21; a new snapshot updates them.

// Helpers of a test file are not inside a test function, where `unwrap` is allowed.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use chart_compiler::s57::{MAX_BYTES, Update, read_catalogue, read_cell};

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

#[test]
fn every_noaa_cell_takes_its_updates() {
    let noaa = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third-party-data/noaa");
    let (mut cells, mut applied, mut features, mut soundings) = (0, 0, 0, 0);
    let mut warnings = Vec::new();
    for area in ["enc-ca", "enc-wa"] {
        for cell in folders(&noaa.join(area)) {
            let root = cell.join("ENC_ROOT");
            let catalogue =
                read_catalogue(&std::fs::read(root.join("CATALOG.031")).unwrap()).unwrap();
            let bytes_of = |file: &str| std::fs::read(root.join(file.replace('\\', "/"))).unwrap();
            for base in catalogue.iter().filter(|e| e.file.ends_with(".000")) {
                let stem = base.file.strip_suffix("000").unwrap();
                let mut listed: Vec<(u32, Vec<u8>, Option<u32>)> = catalogue
                    .iter()
                    .filter_map(|entry| {
                        let number = entry.file.strip_prefix(stem)?.parse().ok()?;
                        (number > 0).then(|| (number, bytes_of(&entry.file), entry.checksum))
                    })
                    .collect();
                listed.sort();
                let updates: Vec<Update<'_>> = listed
                    .iter()
                    .map(|(number, bytes, checksum)| Update {
                        number: *number,
                        bytes: Some(bytes),
                        checksum: *checksum,
                    })
                    .collect();
                let read = read_cell(&bytes_of(&base.file), base.checksum, &updates).unwrap();
                let header = read.cell.header();
                assert_eq!(header.behind, None, "{}: {:?}", base.file, read.warnings);
                assert_eq!(
                    header.update,
                    listed.last().map_or(0, |(number, ..)| *number),
                    "{}",
                    base.file
                );
                cells += 1;
                applied += updates.len();
                features += read.cell.features().len();
                soundings += read
                    .cell
                    .sounding_groups()
                    .iter()
                    .map(|group| group.soundings.len())
                    .sum::<usize>();
                warnings.extend(read.warnings.iter().map(|w| (base.file.clone(), *w)));
            }
        }
    }
    assert_eq!(warnings, []);
    assert_eq!(
        (cells, applied, features, soundings),
        (183, 89, 143_671, 93_176)
    );
}
