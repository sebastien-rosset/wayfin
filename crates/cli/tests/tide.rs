//! SPEC-0256: the tide commands of the headless binary. Stations are fetched only from NOAA, so
//! these run on a directory with none.

#![allow(clippy::expect_used)]

use std::process::{Command, Stdio};

fn run(arguments: &[&str]) -> (bool, String, String) {
    let data = std::env::temp_dir().join(format!(
        "cli-tide-{}-{}",
        std::process::id(),
        std::thread::current().name().unwrap_or_default()
    ));
    std::fs::create_dir_all(&data).expect("directory");
    let output = Command::new(env!("CARGO_BIN_EXE_engine"))
        .arg("--data-dir")
        .arg(data)
        .args(arguments)
        .stdin(Stdio::null())
        .output()
        .expect("the binary runs");
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    (
        output.status.success(),
        text(&output.stdout),
        text(&output.stderr),
    )
}

// SPEC-0256, criterion 8
#[test]
fn the_tool_reads_the_stations_and_says_what_it_cannot() {
    let (success, out, errors) = run(&["tide", "stations"]);
    assert!(success && out.is_empty(), "{out}{errors}");
    let (success, _, errors) = run(&["tide", "at", "9447130"]);
    assert!(!success && errors.contains("9447130"), "{errors}");
    // No area, so nothing is asked of anyone.
    let (success, _, errors) = run(&["tide", "download", "48", "-123", "47", "-122"]);
    assert!(!success && errors.contains("not an area"), "{errors}");
    for arguments in [&["tide"][..], &["tide", "at", "1", "--step", "0"]] {
        let (success, _, errors) = run(arguments);
        assert!(!success && errors.contains("usage"), "{errors}");
    }
}

// SPEC-0257, criterion 6
#[test]
fn a_database_file_is_imported_and_read() {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../engine/src/tides/testdata/stations.tcdb"
    );
    let (success, out, errors) = run(&["tide", "import", file]);
    // One station of the file has no credit, and the tool says so.
    assert!(
        !success && out.contains("2 stations kept") && out.contains("no credit"),
        "{out}{errors}"
    );
    let (_, out, _) = run(&["tide", "stations", "50", "-6", "51", "-5"]);
    assert!(out.contains("above LAT") && out.contains("CC BY"), "{out}");
    let (success, out, errors) = run(&[
        "tide",
        "at",
        "ticon/newlyn",
        "2026-03-20T00:00:00Z",
        "--hours",
        "1",
    ]);
    assert!(
        success && out.contains(" m") && out.contains("CC BY"),
        "{out}{errors}"
    );
    let (success, _, errors) = run(&["tide", "download", "50", "-6", "51", "-5", "--source", "x"]);
    assert!(!success && errors.contains("usage"), "{errors}");
}

// SPEC-0300, criterion 6
#[test]
fn the_tool_lists_the_events() {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../engine/src/tides/testdata/stations.tcdb"
    );
    run(&["tide", "import", file]);
    let (success, out, errors) = run(&[
        "tide",
        "events",
        "ticon/newlyn",
        "2026-03-20T00:00:00Z",
        "--hours",
        "30",
    ]);
    assert!(
        success && out.contains("high water") && out.contains("low water") && out.contains("CC BY"),
        "{out}{errors}"
    );
    let (success, _, errors) = run(&["tide", "events", "ticon/newlyn", "--hours", "9000"]);
    assert!(!success && errors.contains("366 days"), "{errors}");
    let (success, _, errors) = run(&["tide", "events", "nowhere"]);
    assert!(!success && errors.contains("nowhere"), "{errors}");
}
