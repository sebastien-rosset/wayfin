//! SPEC-0305: cloud cover and precipitation through the command line.

#![allow(clippy::expect_used)]

use std::process::Command;

fn run(directory: &std::path::Path, arguments: &[&str]) -> String {
    let done = Command::new(env!("CARGO_BIN_EXE_engine"))
        .arg("--data-dir")
        .arg(directory)
        .args(arguments)
        .output()
        .expect("run");
    assert!(done.status.success(), "{done:?}");
    String::from_utf8(done.stdout).expect("text")
}

/// SPEC-0305, criterion 4: listed once, and sampled in percent and mm/h.
#[test]
fn cloud_and_rain_are_imported_and_printed() {
    let directory = std::env::temp_dir().join(format!("sky-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("directory");
    let file = format!(
        "{}/../ingest/tests/grib2/sky-gfs.grib2",
        env!("CARGO_MANIFEST_DIR")
    );
    run(&directory, &["forecast", "import", &file]);
    let listed = run(&directory, &["forecasts"]);
    assert_eq!(listed.matches("precipitation").count(), 1, "{listed}");
    assert!(listed.contains("cloud cover"), "{listed}");
    let sampled = run(
        &directory,
        &["forecast", "at", "37.5", "-122.5", "2026-12-30T00:00:00Z"],
    );
    assert!(
        sampled.contains("cloud cover ") && sampled.contains(" % ("),
        "{sampled}"
    );
    assert!(
        sampled.contains("precipitation ") && sampled.contains(" mm/h ("),
        "{sampled}"
    );
    let _ = std::fs::remove_dir_all(&directory);
}
