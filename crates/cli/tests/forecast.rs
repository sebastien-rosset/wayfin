//! SPEC-0220: the forecast commands of the headless binary.

#![allow(clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn directory(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("cli-forecast-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("directory");
    path
}

fn run(data: &Path, arguments: &[&str]) -> (bool, String, String) {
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

fn done(data: &Path, arguments: &[&str]) -> String {
    let (success, out, errors) = run(data, arguments);
    assert!(success, "{arguments:?}: {errors}");
    out
}

fn failed(data: &Path, arguments: &[&str]) -> String {
    let (success, out, errors) = run(data, arguments);
    assert!(!success, "{arguments:?}: {out}");
    errors
}

fn test_file(name: &str) -> String {
    format!(
        "{}/../ingest/tests/grib2/{name}",
        env!("CARGO_MANIFEST_DIR")
    )
}

/// A data directory with one forecast, and its id.
fn imported(name: &str) -> (PathBuf, String) {
    let data = directory(name);
    done(
        &data,
        &["forecast", "import", &test_file("gfs-atmos.grib2")],
    );
    let list = done(&data, &["forecasts"]);
    assert_eq!(list.lines().count(), 1, "{list}");
    let id = list.split_whitespace().next().expect("an id").to_owned();
    (data, id)
}

/// SPEC-0220, criteria 1, 4 and 5: what was imported is sampled by a later run of the tool.
#[test]
fn a_forecast_is_imported_listed_and_sampled() {
    let (data, _) = imported("sample");
    let at = |time: &str| done(&data, &["forecast", "at", "38.5", "-123.5", time]);
    let there = at("2026-12-30T00:00:00Z").to_lowercase();
    assert!(
        there.contains("wind") && there.contains("m/s") && !there.contains("beyond horizon"),
        "{there}"
    );
    let later = at("2026-12-31T06:00:00Z").to_lowercase();
    assert!(
        later.contains("beyond horizon") && !later.contains("m/s"),
        "{later}"
    );
    // Now, whenever that is.
    let now = done(&data, &["forecast", "at", "38.5", "-123.5"]);
    assert!(now.to_lowercase().contains("wind"), "{now}");
    let elsewhere = done(&data, &["forecast", "at", "0", "0", "2026-12-30T00:00:00Z"]);
    assert_eq!(elsewhere, "");
}

/// SPEC-0220, criteria 8 to 10: a second import, a refused file and a deletion.
#[test]
fn a_forecast_is_deleted_and_what_cannot_be_done_fails() {
    let (data, id) = imported("delete");
    done(
        &data,
        &["forecast", "import", &test_file("gfs-atmos.grib2")],
    );
    let list = done(&data, &["forecasts"]);
    assert_eq!(list.lines().count(), 1, "{list}");
    let errors = failed(&data, &["forecast", "import", &test_file("edition1.grib")]);
    assert!(errors.contains("not imported"), "{errors}");
    assert_eq!(done(&data, &["forecasts"]), list);
    for arguments in [
        &["forecast", "at", "91", "0"][..],
        &["forecast", "at", "38.5", "-123.5", "tomorrow"],
        &["forecast", "delete", "x"],
    ] {
        failed(&data, arguments);
    }
    done(&data, &["forecast", "delete", &id]);
    assert_eq!(done(&data, &["forecasts"]), "");
    let errors = failed(&data, &["forecast", "delete", &id]);
    assert!(errors.contains("no forecast has the id"), "{errors}");
}

/// SPEC-0220, criterion 11: every command says that the store cannot be read, and gives no value.
#[test]
fn a_store_that_cannot_be_read_is_said_by_every_command() {
    let data = directory("unreadable");
    std::fs::write(data.join("forecasts.sqlite"), vec![7u8; 4096]).expect("garbage");
    let file = test_file("gfs-atmos.grib2");
    for arguments in [
        &["forecasts"][..],
        &["forecast", "import", &file],
        &["forecast", "delete", "1"],
        &["forecast", "at", "38.5", "-123.5"],
    ] {
        let errors = failed(&data, arguments);
        assert!(errors.contains("cannot be read"), "{arguments:?}: {errors}");
    }
}

/// SPEC-0221, criterion 5: a download out of range is refused before anything is asked.
#[test]
fn a_download_out_of_range_is_refused() {
    let data = directory("download-range");
    let said = failed(&data, &["forecast", "download", "49", "-125", "47", "-122"]);
    assert!(said.contains("not downloaded"), "{said}");
    let said = failed(
        &data,
        &[
            "forecast", "download", "47", "-125", "49", "-122", "--step", "2",
        ],
    );
    assert!(said.contains("1, 3, 6 or 12"), "{said}");
    assert!(done(&data, &["forecasts"]).is_empty());
}

/// SPEC-0261, criteria 1, 6 and 7: current and water level files through the same commands.
#[test]
fn a_current_file_is_imported_listed_sampled_and_deleted() {
    let data = directory("waters");
    let water = |name: &str| {
        format!(
            "{}/../s100-grid/tests/data/{name}",
            env!("CARGO_MANIFEST_DIR")
        )
    };
    let current = water("s111-1.0-noaa.h5");
    done(&data, &["forecast", "import", &current]);
    let again = done(&data, &["forecast", "import", &current]);
    assert!(again.starts_with("0 added, 0 replaced"), "{again}");
    done(&data, &["forecast", "import", &water("s104-2.0-noaa.h5")]);
    let list = done(&data, &["forecasts"]);
    assert_eq!(list.lines().count(), 2, "{list}");
    assert!(
        list.contains("current at 4.5 m") && list.contains("water level above"),
        "{list}"
    );
    let errors = failed(&data, &["forecast", "import", &water("refused-product.h5")]);
    assert!(errors.contains("not imported"), "{errors}");
    for line in list.lines() {
        let id = line.split_whitespace().next().expect("an id");
        done(&data, &["forecast", "delete", id]);
    }
    assert_eq!(done(&data, &["forecasts"]), "");
}

/// SPEC-0281, criteria 3 and 8: asked for where NOAA has no model, so that no server is asked.
#[test]
fn currents_where_no_model_is_are_refused() {
    let data = directory("currents-nowhere");
    let errors = failed(&data, &["forecast", "currents", "0", "0", "1", "1"]);
    assert!(errors.contains("no NOAA current model"), "{errors}");
}
