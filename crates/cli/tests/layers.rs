//! SPEC-0355: cloud layers, precipitation type and visibility through the command line.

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

/// SPEC-0355, criteria 5 and 9: listed once, and printed in percent, words and kilometres.
#[test]
fn layers_type_and_visibility_are_imported_and_printed() {
    let directory = std::env::temp_dir().join(format!("layers-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("directory");
    let file = format!(
        "{}/../ingest/tests/grib2/layers-gfs.grib2",
        env!("CARGO_MANIFEST_DIR")
    );
    run(&directory, &["forecast", "import", &file]);
    let listed = run(&directory, &["forecasts"]);
    assert_eq!(listed.matches("precipitation type").count(), 1, "{listed}");
    let sampled = run(
        &directory,
        &["forecast", "at", "37.5", "-122.5", "2027-01-02T00:00:00Z"],
    );
    for layer in ["low cloud ", "middle cloud ", "high cloud "] {
        let line = sampled
            .lines()
            .find(|line| line.trim_start().starts_with(layer));
        assert!(line.is_some_and(|line| line.contains(" % (")), "{sampled}");
    }
    let types = [
        "none",
        "rain",
        "freezing rain",
        "snow",
        "mixed",
        "ice pellets",
    ];
    assert!(
        types
            .iter()
            .any(|kind| sampled.contains(&format!("precipitation type {kind} ("))),
        "{sampled}"
    );
    assert!(
        sampled.contains("visibility ") && sampled.contains(" km ("),
        "{sampled}"
    );
    let _ = std::fs::remove_dir_all(&directory);
}
