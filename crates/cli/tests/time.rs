//! SPEC-0155 criteria 15 and 17: the `time` and `timezones status` commands.

#![allow(clippy::expect_used)]

use std::path::PathBuf;
use std::process::{Command, Output};

fn folder(name: &str, settings: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("time-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("a folder");
    std::fs::write(
        folder.join("display.toml"),
        format!("schema = 1\n{settings}"),
    )
    .expect("written");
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

fn out(output: &Output) -> String {
    assert!(output.status.success(), "{output:?}");
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn time_prints_the_display_zone_or_a_place_with_its_offset() {
    let data = folder("prints", "time_zone = \"fixed\"\ntime_offset = 345\n");
    let shown = out(&run(&data, &["time"]));
    assert!(shown.trim_end().ends_with(" UTC+5:45"), "{shown}");
    let place = out(&run(&data, &["time", "21.305", "-157.87"]));
    assert!(
        place.trim_end().ends_with(" UTC-10 Pacific/Honolulu"),
        "{place}"
    );
    assert!(!run(&data, &["time", "91", "0"]).status.success());
    assert!(!run(&data, &["time", "0"]).status.success());
}

#[test]
fn status_prints_the_releases_and_where_the_file_came_from() {
    let data = folder("status", "");
    let status = out(&run(&data, &["timezones", "status"]));
    assert!(status.contains("rules 20"), "{status}");
    assert!(status.contains("map 20"), "{status}");
    assert!(status.contains("made "), "{status}");
    assert!(status.contains("built in"), "{status}");
}
