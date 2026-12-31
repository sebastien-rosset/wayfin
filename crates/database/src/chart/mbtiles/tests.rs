//! SPEC-0239, criteria 1 to 3.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use super::*;

struct Dir(PathBuf);

/// A zoom, a column, a row from the south and a picture.
type Tile<'a> = (u8, u32, u32, &'a [u8]);

impl Dir {
    fn new() -> Self {
        static MADE: AtomicU64 = AtomicU64::new(0);
        let n = MADE.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("mbtiles-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }

    /// An MBTiles file of the metadata and the tiles.
    fn file(&self, name: &str, metadata: &[(&str, &str)], tiles: &[Tile<'_>]) -> PathBuf {
        let path = self.0.join(name);
        let _ = std::fs::remove_file(&path);
        let source = Connection::open(&path).unwrap();
        source
            .execute_batch(
                "CREATE TABLE metadata(name TEXT, value TEXT); CREATE TABLE \
                 tiles(zoom_level INTEGER, tile_column INTEGER, tile_row INTEGER, tile_data BLOB)",
            )
            .unwrap();
        for (name, value) in metadata {
            source
                .execute("INSERT INTO metadata VALUES (?1, ?2)", [name, value])
                .unwrap();
        }
        for (z, x, y, picture) in tiles {
            let row = params![z, x, y, picture];
            source
                .execute("INSERT INTO tiles VALUES (?1, ?2, ?3, ?4)", row)
                .unwrap();
        }
        path
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nA";
const JPEG: &[u8] = b"\xff\xd8\xffB";
const WEBP: &[u8] = b"RIFF\x04\0\0\0WEBPC";

fn tile(charts: &Charts, number: &str, zoom: u8, x: u32, y: u32) -> Option<Vec<u8>> {
    charts.raster_tile(number, zoom, x, y).unwrap()
}

#[test]
fn tiles_are_kept_as_they_are_counted_from_the_north() {
    let dir = Dir::new();
    let file = dir.file(
        "bay.mbtiles",
        &[
            ("name", "The bay"),
            ("bounds", "-123.5, 47.5, -122.5, 48.5"),
        ],
        &[(2, 0, 3, PNG), (3, 1, 0, JPEG), (3, 2, 1, WEBP)],
    );
    let mut charts = Charts::open(&dir.0).unwrap();
    let chart = charts.add_mbtiles(&file).unwrap();
    let expected = RasterChart {
        number: "bay".into(),
        name: "The bay".into(),
        scale: None,
        bounds: Area {
            south: 47.5,
            north: 48.5,
            west: -123.5,
            east: -122.5,
        },
        min_zoom: 2,
        max_zoom: 3,
    };
    assert_eq!(chart, expected);
    assert_eq!(charts.rasters().unwrap(), [chart]);
    assert_eq!(tile(&charts, "bay", 2, 0, 0).as_deref(), Some(PNG));
    assert_eq!(tile(&charts, "bay", 3, 1, 7).as_deref(), Some(JPEG));
    assert_eq!(tile(&charts, "bay", 3, 2, 6).as_deref(), Some(WEBP));
}

#[test]
fn without_name_or_bounds_they_come_from_the_file_and_its_finest_tiles() {
    let dir = Dir::new();
    let mut charts = Charts::open(&dir.0).unwrap();
    let not_bounds = [
        "",
        "1,2,3",
        "5,0,4,1",
        "0,2,1,1",
        "-181,0,1,1",
        "0,0,181,1",
        "0,-91,1,1",
        "0,0,1,91",
    ];
    for text in not_bounds {
        // Two of the finest tiles, and a coarse one after them.
        let tiles = [(2, 2, 2, PNG), (2, 1, 1, PNG), (1, 0, 0, PNG)];
        let file = dir.file("world.mbtiles", &[("bounds", text)], &tiles);
        let chart = charts.add_mbtiles(&file).unwrap();
        assert_eq!(chart.name, "world");
        assert_eq!((chart.min_zoom, chart.max_zoom), (1, 2));
        let bounds = chart.bounds;
        assert_eq!((bounds.west, bounds.east), (-90.0, 90.0), "{text}");
        assert!((bounds.north - 66.513_260).abs() < 1e-5, "{}", bounds.north);
        assert!((bounds.south + 66.513_260).abs() < 1e-5, "{}", bounds.south);
    }
}

#[test]
fn a_file_that_cannot_be_kept_is_refused_and_changes_nothing() {
    let dir = Dir::new();
    let mut charts = Charts::open(&dir.0).unwrap();
    let good = dir.file("a.mbtiles", &[], &[(0, 0, 0, PNG)]);
    let kept = charts.add_mbtiles(&good).unwrap();
    let large = [PNG, &vec![0; MAX_TILE]].concat();
    let cases: [(&[Tile<'_>], &str); 7] = [
        (&[], "no tiles"),
        (&[(0, 0, 0, b"\x1a\x2bvector")], "not a PNG"),
        (&[(23, 0, 0, PNG)], "outside"),
        (&[(1, 2, 0, PNG)], "outside"),
        (&[(1, 0, 2, PNG)], "outside"),
        (&[(0, 0, 0, &large)], "too large"),
        (&[(0, 0, 0, PNG), (0, 0, 0, PNG)], "twice"),
    ];
    for (tiles, why) in cases {
        let file = dir.file("a.mbtiles", &[], tiles);
        let failed = charts.add_mbtiles(&file);
        assert!(
            matches!(&failed, Err(MbtilesError::Refused(said)) if said.contains(why)),
            "{why}: {failed:?}"
        );
        assert_eq!(charts.rasters().unwrap(), std::slice::from_ref(&kept));
        assert_eq!(tile(&charts, "a", 0, 0, 0).as_deref(), Some(PNG));
    }
    let text = dir.0.join("b.mbtiles");
    std::fs::write(&text, b"SQLite format 3\0 and nothing more").unwrap();
    for file in [text, dir.0.join("none.mbtiles")] {
        let failed = charts.add_mbtiles(&file);
        assert!(
            matches!(failed, Err(MbtilesError::Refused(_))),
            "{failed:?}"
        );
    }
}
