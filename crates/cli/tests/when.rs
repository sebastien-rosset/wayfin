//! SPEC-0293, criterion 14: the time arguments of the headless binary.

#![allow(clippy::expect_used)]

use std::process::{Command, Stdio};

fn run(arguments: &[&str]) -> (bool, String, String) {
    let data = std::env::temp_dir().join(format!(
        "cli-when-{}-{}",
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

const LOCAL: &str = "2026-03-19T17:00[America/Los_Angeles]";

#[test]
fn a_local_time_is_taken_and_the_answer_is_in_utc() {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../engine/src/tides/testdata/stations.tcdb"
    );
    run(&["tide", "import", file]);
    let tide = |time| run(&["tide", "at", "ticon/newlyn", time, "--hours", "0"]);
    let (success, local, errors) = tide(LOCAL);
    assert!(success, "{errors}");
    assert!(local.contains("2026-03-20T00:00:00.000Z"), "{local}");
    assert_eq!(local, tide("2026-03-20T00:00Z").1);
}

#[test]
fn every_time_argument_takes_the_text_forms() {
    for arguments in [
        &["values", "--from", LOCAL, "--to", "now"][..],
        &["export", "--from", LOCAL],
        &["forecast", "at", "50", "-5", LOCAL],
        &["variation", "50", "-5", LOCAL],
    ] {
        let (success, out, errors) = run(arguments);
        assert!(success, "{arguments:?}: {out}{errors}");
    }
}

#[test]
fn a_time_that_names_no_instant_is_refused() {
    let skipped = "2027-03-14T02:30[America/Los_Angeles]";
    for arguments in [
        &["values", "--from", skipped][..],
        &["export", "--to", skipped],
        &["forecast", "at", "50", "-5", skipped],
        &["tide", "at", "ticon/newlyn", skipped],
        &["variation", "50", "-5", skipped],
    ] {
        let (success, _, errors) = run(arguments);
        assert!(
            !success && errors.contains("skips that time"),
            "{arguments:?}: {errors}"
        );
    }
    let (success, _, errors) = run(&["forecast", "at", "50", "-5", "2027-03-14T02:30"]);
    assert!(!success && errors.contains("usage"), "{errors}");
}
