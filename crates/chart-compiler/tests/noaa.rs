//! SPEC-0185, criterion 10: every base cell of the NOAA snapshot is read with its checksum.
//!
//! SPEC-0186, criterion 10: and with its updates, none is behind or refused.
//!
//! The figures are those of the snapshot fetched on 2027-01-01; a new snapshot updates them. Of the
//! features, 231 are bridges that the conversion adds over their spans (SPEC-0312).

// Helpers of a test file are not inside a test function, where `unwrap` is allowed.
#![allow(clippy::unwrap_used)]

use chart::model::Code;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use chart::model::{Cell, Class, Geometry};
use chart::pieces::{Point, Shape, covers};
use chart_compiler::compile::compile;
use chart_compiler::s57::{MAX_BYTES, Update, Warning, read_catalogue, read_cell};
use database::chart::Charts;
use engine_api::Area;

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
    for area in ["enc-ca", "enc-ca-coast", "enc-wa"] {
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
                        // SPEC-0202, criterion 6: converting adds names and drops no feature.
                        assert!(read.cell.features().iter().all(|f| !f.name.is_empty()
                            && f.attributes.iter().all(|a| matches!(a.code, Code::Name(_)))));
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
    assert_eq!((cells, features, soundings), (226, 173_134, 125_297));
    // S-101 does not allow every value that the cells hold (SPEC-0202, criterion 5).
    let all = warnings.len();
    warnings.retain(|(_, warning)| !matches!(warning, Warning::Disallowed { .. }));
    assert_eq!(all - warnings.len(), 717);
    assert_eq!(warnings, []);
}

#[test]
fn every_noaa_cell_takes_its_updates() {
    let noaa = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third-party-data/noaa");
    let (mut cells, mut applied, mut features, mut soundings) = (0, 0, 0, 0);
    let mut warnings = Vec::new();
    for area in ["enc-ca", "enc-ca-coast", "enc-wa"] {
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
    // S-101 does not allow every value that the cells hold (SPEC-0202, criterion 5).
    let all = warnings.len();
    warnings.retain(|(_, warning)| !matches!(warning, Warning::Disallowed { .. }));
    assert_eq!(all - warnings.len(), 726);
    assert_eq!(warnings, []);
    assert_eq!(
        (cells, applied, features, soundings),
        (226, 130, 173_598, 125_327)
    );
}

/// Every `ENC_ROOT` of the snapshot.
fn exchange_sets() -> Vec<PathBuf> {
    let noaa = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third-party-data/noaa");
    ["enc-ca", "enc-ca-coast", "enc-wa"]
        .iter()
        .flat_map(|area| folders(&noaa.join(area)))
        .map(|cell| cell.join("ENC_ROOT"))
        .collect()
}

/// The cells of an exchange set with their updates.
fn read_set(root: &Path) -> Vec<Cell> {
    let bytes_of = |file: &str| std::fs::read(root.join(file.replace('\\', "/"))).unwrap();
    let catalogue = read_catalogue(&bytes_of("CATALOG.031")).unwrap();
    catalogue
        .iter()
        .filter(|e| e.file.ends_with(".000"))
        .map(|base| {
            let stem = base.file.strip_suffix("000").unwrap();
            let mut listed: Vec<(u32, Vec<u8>, Option<u32>)> = catalogue
                .iter()
                .filter_map(|entry| {
                    let number = entry.file.strip_prefix(stem)?.parse().ok()?;
                    (number > 0).then(|| (number, bytes_of(&entry.file), entry.checksum))
                })
                .collect();
            listed.sort_by_key(|update| update.0);
            let updates: Vec<Update<'_>> = listed
                .iter()
                .map(|(number, bytes, checksum)| Update {
                    number: *number,
                    bytes: Some(bytes),
                    checksum: *checksum,
                })
                .collect();
            read_cell(&bytes_of(&base.file), base.checksum, &updates)
                .unwrap()
                .cell
        })
        .collect()
}

fn rings(cell: &Cell, geometry: &Geometry) -> Option<Vec<Vec<Point>>> {
    let Geometry::Area { outer, holes } = geometry else {
        return None;
    };
    let ring = |ring| {
        let mut points: Vec<Point> = cell.positions(ring).into_iter().map(Point::new).collect();
        points.pop();
        points
    };
    Some(
        std::iter::once(outer)
            .chain(holes)
            .map(|r| ring(r))
            .collect(),
    )
}

/// SPEC-0187, criterion 9.
#[test]
fn the_noaa_cells_compile_into_a_store_that_holds_them() {
    let data = std::env::temp_dir().join(format!("noaa-charts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir(&data).unwrap();
    let mut cells = Vec::new();
    for set in exchange_sets() {
        let report = compile(&set, &data).unwrap();
        assert!(!report.failed(), "{report:?}");
        cells.extend(report.cells);
    }
    assert_eq!(cells.len(), 226);
    let charts = Charts::open(&data).unwrap();
    assert_eq!(charts.cells().unwrap().len(), 226);

    // SPEC-0200, criterion 7: every file that a feature names and its set carries is kept.
    let mut kept = 0;
    for set in exchange_sets() {
        for cell in folders(&set) {
            let name = cell.file_name().unwrap().to_str().unwrap().to_owned();
            for file in charts.referred(&name).unwrap() {
                if let Ok(disk) = std::fs::read(cell.join(&file)) {
                    assert_eq!(
                        charts.file(&name, &file).unwrap(),
                        Some(disk),
                        "{name} {file}"
                    );
                    kept += 1;
                }
            }
        }
    }
    assert!(kept >= 400, "{kept}");

    // Each area of each cell, from the reader itself.
    let mut areas = Vec::new();
    let mut places = Vec::new();
    let mut placeless = Vec::new();
    let (mut features, mut soundings) = (0, 0);
    for set in exchange_sets() {
        for cell in read_set(&set) {
            let name = cell.header().name.clone();
            features += cell.features().len();
            soundings += cell
                .sounding_groups()
                .iter()
                .map(|group| group.soundings.len())
                .sum::<usize>();
            for (place, feature) in cell.features().iter().enumerate() {
                if feature.geometry == Geometry::None {
                    placeless.push((name.clone(), place));
                }
                if let Some(rings) = rings(&cell, &feature.geometry) {
                    // With its box, so that most places are passed over at once.
                    let bounds = Shape::Area(rings.clone()).bounds().unwrap();
                    areas.push((name.clone(), place, rings, bounds));
                }
            }
            places.extend(
                cell.nodes()
                    .iter()
                    .step_by(97)
                    .map(|n| Point::new(n.position)),
            );
        }
    }
    assert_eq!((features, soundings), (173_598, 125_327));
    let held: usize = charts
        .find(
            &Area {
                south: -90.0,
                north: 90.0,
                west: -180.0,
                east: 180.0,
            },
            Some(&[Class::Soundings]),
        )
        .unwrap()
        .iter()
        .flat_map(|found| &found.pieces)
        .map(|piece| match &piece.shape {
            Shape::Soundings(some) => some.len(),
            _ => 0,
        })
        .sum();
    assert_eq!(held, 125_327);

    // The features, from the store and not the reader: those that are somewhere by one search,
    // those that are nowhere one by one.
    let everywhere = Area {
        south: -90.0,
        north: 90.0,
        west: -180.0,
        east: 180.0,
    };
    let somewhere = charts.find(&everywhere, None).unwrap().len();
    let nowhere = placeless
        .iter()
        .filter(|(cell, place)| charts.feature(cell, *place).unwrap().is_some())
        .count();
    assert_eq!(somewhere + nowhere, 173_598);

    let step = (places.len() / 1000).max(1);
    let (mut asked, mut inside) = (0, 0);
    for near in places.iter().step_by(step) {
        // Beside a charted position rather than on it, where boundaries run.
        let at = Point {
            longitude: near.longitude + 1_373,
            latitude: near.latitude + 2_111,
        };
        let (longitude, latitude) = at.degrees();
        let area = Area {
            south: latitude,
            north: latitude,
            west: longitude,
            east: longitude,
        };
        let stored: BTreeSet<(String, usize)> = charts
            .find(&area, None)
            .unwrap()
            .into_iter()
            .filter(|found| {
                found
                    .pieces
                    .iter()
                    .any(|p| matches!(&p.shape, Shape::Area(rings) if covers(rings, at)))
            })
            .map(|found| (found.cell, found.place))
            .collect();
        let read: BTreeSet<(String, usize)> = areas
            .iter()
            .filter(|(_, _, rings, b)| {
                (b.west..=b.east).contains(&at.longitude)
                    && (b.south..=b.north).contains(&at.latitude)
                    && covers(rings, at)
            })
            .map(|(cell, place, _, _)| (cell.clone(), *place))
            .collect();
        assert_eq!(stored, read, "{at:?}");
        asked += 1;
        inside += read.len();
    }
    assert!(asked >= 1000 && inside > asked, "{asked} {inside}");
    let _ = std::fs::remove_dir_all(&data);
}
