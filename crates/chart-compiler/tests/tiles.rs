//! SPEC-0322, criteria 1 and 7: a compiled cell has its tiles in the store.

#![allow(clippy::unwrap_used)]

use std::path::Path;

use database::chart::Charts;

#[test]
fn a_compiled_cell_has_tiles_that_go_with_it() {
    let source =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third-party-data/noaa/enc-wa/US5SEAJK");
    let data = std::env::temp_dir().join(format!("tiles-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).unwrap();
    chart_compiler::compile::compile(&source, &data).unwrap();
    let mut charts = Charts::open(&data).unwrap();
    let tiles = charts.vector_tiles("US5SEAJK").unwrap();
    assert!(!tiles.is_empty());
    for tile in tiles.values() {
        assert!(tile.areas.iter().all(|area| !area.triangles.is_empty()));
    }
    // Compiled again, the same tiles and no more.
    chart_compiler::compile::compile(&source, &data).unwrap();
    assert_eq!(charts.vector_tiles("US5SEAJK").unwrap(), tiles);
    assert!(charts.remove("US5SEAJK").unwrap());
    assert!(charts.vector_tiles("US5SEAJK").unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&data);
}
