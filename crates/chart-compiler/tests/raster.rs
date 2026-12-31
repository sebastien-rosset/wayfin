//! SPEC-0237, criteria 8 and 9: the compiler itself adds a raster chart.

#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use chart::report::{Line, read};
use database::chart::Charts;

struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("raster-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A Mercator chart of 4 by 2 pixels, all of one colour.
fn chart(name: &str) -> Vec<u8> {
    let mut bytes = format!(
        "BSB/NA={name},NU=12,RA=4,2\r\nKNP/SC=5000,GD=WGS84,PR=MERCATOR\r\nRGB/1,9,8,7\r\n\
         REF/1,0,0,48.01,-123.02\r\nREF/2,4,0,48.01,-122.98\r\nREF/3,0,2,47.99,-123.02\r\n"
    )
    .into_bytes();
    bytes.extend([0x1a, 0, 1]);
    for row in 1..=2 {
        // Colour 1, four pixels.
        bytes.extend([row, 0x40 | 3, 0]);
    }
    bytes
}

fn add(dir: &Path, bytes: &[u8]) -> (bool, Line) {
    let file = dir.join("chart.kap");
    std::fs::write(&file, bytes).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_chart-compiler"))
        .arg("add-raster")
        .arg(file)
        .arg(dir.join("data"))
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    (output.status.success(), read(text.trim_end()).unwrap())
}

/// SPEC-0239, criterion 1: an MBTiles file is told by its first bytes.
#[test]
fn an_mbtiles_file_is_added() {
    let dir = Dir::new();
    let file = dir.0.join("harbour.sqlite");
    rusqlite::Connection::open(&file)
        .unwrap()
        .execute_batch(
            "CREATE TABLE tiles(zoom_level, tile_column, tile_row, tile_data); \
             INSERT INTO tiles VALUES (0, 0, 0, x'ffd8ff00')",
        )
        .unwrap();
    let (ok, line) = add(&dir.0, &std::fs::read(&file).unwrap());
    assert!(ok, "{line:?}");
    let Line::Raster(chart) = line else {
        panic!("{line:?}");
    };
    // The test's file is written under the name `chart.kap`.
    assert_eq!((chart.number.as_str(), chart.max_zoom), ("chart", 0));
}

#[test]
fn a_chart_is_added_and_a_refused_one_changes_nothing() {
    let dir = Dir::new();
    let (ok, line) = add(&dir.0, &chart("Old"));
    let Line::Raster(old) = line else {
        panic!("{line:?}");
    };
    assert!(ok);
    assert_eq!((old.number.as_str(), old.scale), ("12", Some(5_000)));
    let (ok, _) = add(&dir.0, &chart("New"));
    assert!(ok);
    let (ok, line) = add(&dir.0, b"not a chart");
    assert!(!ok);
    assert!(matches!(line, Line::NotARaster(why) if why == "it is not a KAP chart"));

    let charts = Charts::open(&dir.0.join("data")).unwrap();
    let stored = charts.rasters().unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].name, "New");
    let zoom = stored[0].max_zoom;
    let across = f64::from(1_u32 << zoom);
    // The tile of the chart's middle.
    let x = ((180.0 - 123.0) / 360.0 * across) as u32;
    let y =
        ((1.0 - 48.0_f64.to_radians().tan().asinh() / std::f64::consts::PI) / 2.0 * across) as u32;
    let tile = charts.raster_tile("12", zoom, x, y).unwrap().unwrap();
    assert_eq!(&tile[8..12], b"WEBP");
}

/// SPEC-0240, criteria 1 and 4: a GeoTIFF is told by its first bytes and known by its file's name,
/// and a refused one leaves the store as it was.
#[test]
fn a_geotiff_is_added_and_a_refused_one_changes_nothing() {
    let dir = Dir::new();
    let geotiff = include_bytes!("../src/geotiff/jpeg.tif");
    let (ok, line) = add(&dir.0, geotiff);
    assert!(ok, "{line:?}");
    let Line::Raster(made) = line else {
        panic!("{line:?}");
    };
    // The test's file is written under the name `chart.kap`.
    assert_eq!(
        (made.number.as_str(), made.name.as_str()),
        ("chart", "chart")
    );
    let (ok, line) = add(&dir.0, &geotiff[..geotiff.len() / 2]);
    assert!(!ok, "{line:?}");
    let charts = Charts::open(&dir.0.join("data")).unwrap();
    assert_eq!(charts.rasters().unwrap(), [made]);
}
