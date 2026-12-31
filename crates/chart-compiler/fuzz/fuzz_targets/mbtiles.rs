#![no_main]

use libfuzzer_sys::fuzz_target;

// SPEC-0238, criterion 4: the reading of an MBTiles file, through the compiler.
fuzz_target!(|bytes: &[u8]| {
    let dir = std::env::temp_dir().join(format!("fuzz-mbtiles-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("map.mbtiles");
    let mut database = b"SQLite format 3\0".to_vec();
    database.extend_from_slice(bytes.get(16..).unwrap_or_default());
    if std::fs::write(&file, database).is_ok() {
        let _ = chart_compiler::raster::add_raster(&file, &dir);
    }
});
