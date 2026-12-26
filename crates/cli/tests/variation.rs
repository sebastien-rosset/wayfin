//! SPEC-0148 criterion 12: the `variation` command.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::PathBuf;
use std::process::{Command, Output};

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("variation-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("a folder");
    let mut text = String::from("2025.0 TEST 01/01/2025\n");
    for n in 1..=12 {
        for m in 0..=n {
            // An axial dipole tilted to give some variation to the west on the meridian of 0.
            let g = if (n, m) == (1, 0) { -29_000 } else { 0 };
            let h = if (n, m) == (1, 1) { 3_000 } else { 0 };
            text.push_str(&format!("{n} {m} {g} {h} 0 0\n"));
        }
    }
    std::fs::write(folder.join("WMM.COF"), text + "999999\n").expect("written");
    folder
}

fn run(data: &PathBuf, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_engine"))
        .arg("--data-dir")
        .arg(data)
        .args(arguments)
        .output()
        .expect("run")
}

#[test]
fn it_prints_the_variation_with_its_side_uncertainty_and_model() {
    let data = folder("prints");
    let output = run(&data, &["variation", "0", "0", "2026-01-01"]);
    assert!(output.status.success());
    let out = String::from_utf8_lossy(&output.stdout);
    // atan(3000 * 1.0034 / (29000 * 1.0034)) west.
    assert!(
        out.starts_with("variation 5.91 deg W, uncertainty 0.32 deg, TEST until 2030"),
        "{out}"
    );
    let late = run(&data, &["variation", "0", "0", "2031-01-01"]);
    assert!(String::from_utf8_lossy(&late.stdout).contains("model out of date"));
    // With no date, today.
    assert!(run(&data, &["variation", "0", "0"]).status.success());
}

#[test]
fn what_does_not_read_or_has_no_answer_fails() {
    let data = folder("fails");
    for arguments in [
        &["variation"][..],
        &["variation", "91", "0"],
        &["variation", "0", "east"],
        &["variation", "0", "0", "2026-02-30"],
        &["variation", "0", "0", "today"],
        &["variation", "0", "0", "2000-01-01"],
        &["variation", "0", "0", "2026-01-01", "more"],
    ] {
        let output = run(&data, arguments);
        assert!(!output.status.success(), "{arguments:?}");
        assert!(output.stdout.is_empty(), "{arguments:?}");
    }
}

#[test]
fn a_model_file_that_is_not_used_is_said_and_the_built_in_model_answers() {
    let data = folder("bad");
    std::fs::write(data.join("WMM.COF"), "nonsense").expect("written");
    let output = run(&data, &["variation", "0", "0", "2026-01-01"]);
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("WMM.COF: "));
    assert!(String::from_utf8_lossy(&output.stdout).contains("WMM-2025 until 2030"));
}
