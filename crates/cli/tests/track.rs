//! SPEC-0105: the track command of the headless binary (criteria 3, 6, 7 and 10).

#![allow(clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const HEADER: &str = "time,navigation.position.latitude,navigation.position.longitude\n";

fn directory(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("cli-track-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(path.join("recorded/default")).expect("directory");
    let rows: String = ["23T23:59:50", "24T00:00:00", "24T23:59:59", "25T00:00:00"]
        .iter()
        .map(|time| format!("2026-12-{time}Z,48.000000,-4.000000\n"))
        .collect();
    std::fs::write(
        path.join("recorded/default/20261223T235950Z.csv"),
        format!("{HEADER}{rows}"),
    )
    .expect("write");
    path
}

fn run(data: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_engine"))
        .arg("--data-dir")
        .arg(data)
        .arg("track")
        .args(arguments)
        .stdin(Stdio::null())
        .output()
        .expect("the binary runs")
}

fn points(output: &Output) -> usize {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout)
        .matches("<trkpt ")
        .count()
}

fn failed(data: &Path, arguments: &[&str]) -> String {
    let output = run(data, arguments);
    assert!(!output.status.success(), "{arguments:?}");
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn a_date_alone_is_the_whole_day() {
    let data = directory("dates");
    assert_eq!(points(&run(&data, &[])), 4);
    let day = ["--from", "2026-12-24", "--to", "2026-12-24"];
    assert_eq!(points(&run(&data, &day)), 2);
    let from = ["--from", "2026-12-24T23:59:59Z", "default"];
    assert_eq!(points(&run(&data, &from)), 2);
    assert_eq!(points(&run(&data, &["--gap", "3600"])), 4);
}

#[test]
fn what_cannot_be_done_ends_with_a_failure_that_says_why() {
    let data = directory("failures");
    for arguments in [
        &["--from"][..],
        &["--from", "yesterday"],
        &["--to", "2026-02-30"],
        &["--gap", "0"],
        &["--gap", "soon"],
        &["--unknown", "1"],
        &["default", "other"],
    ] {
        assert!(failed(&data, arguments).contains("usage:"), "{arguments:?}");
    }
    assert!(failed(&data, &["season"]).contains("no recording season"));
    assert!(failed(&data, &["--from", "2027-01-01"]).contains("no position"));
}

#[test]
fn a_damaged_line_is_said_after_the_track_is_written() {
    let data = directory("damaged");
    std::fs::write(
        data.join("recorded/default/20261226T000000Z.csv"),
        format!("{HEADER}rubbish\n"),
    )
    .expect("write");
    let output = run(&data, &[]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).ends_with("</gpx>\n"));
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(errors.contains("20261226T000000Z.csv"), "{errors}");
}

#[test]
fn no_file_of_the_data_directory_is_changed() {
    let data = directory("untouched");
    let folder = data.join("recorded/default");
    // What a compression that was cut short leaves.
    for name in ["20261223T235950Z.csv.gz", "20261226T000000Z.csv.gz.part"] {
        std::fs::write(folder.join(name), b"not gzip").expect("write");
    }
    let list = || {
        let mut found: Vec<(PathBuf, Vec<u8>)> = Vec::new();
        let mut folders = vec![data.clone()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).expect("list") {
                let path = entry.expect("entry").path();
                if path.is_dir() {
                    folders.push(path.clone());
                    found.push((path, Vec::new()));
                } else {
                    let bytes = std::fs::read(&path).expect("read");
                    found.push((path, bytes));
                }
            }
        }
        found.sort();
        found
    };
    let before = list();
    run(&data, &[]);
    assert_eq!(list(), before);
}

#[test]
fn an_output_that_nobody_reads_is_no_failure() {
    let data = directory("closed");
    let rows: String = (0..3000)
        .map(|n| {
            format!(
                "2026-12-26T{:02}:{:02}:00Z,48.000000,-4.000000\n",
                n / 60,
                n % 60
            )
        })
        .collect();
    std::fs::write(
        data.join("recorded/default/20261226T000000Z.csv"),
        format!("{HEADER}{rows}"),
    )
    .expect("write");
    let mut child = Command::new(env!("CARGO_BIN_EXE_engine"))
        .arg("--data-dir")
        .arg(&data)
        .arg("track")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary runs");
    drop(child.stdout.take());
    let output = child.wait_with_output().expect("ends");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[cfg(target_os = "linux")]
#[test]
fn an_output_that_cannot_be_written_is_a_failure() {
    let data = directory("full");
    let full = std::fs::File::options()
        .write(true)
        .open("/dev/full")
        .expect("opens");
    let output = Command::new(env!("CARGO_BIN_EXE_engine"))
        .arg("--data-dir")
        .arg(&data)
        .arg("track")
        .stdin(Stdio::null())
        .stdout(Stdio::from(full))
        .stderr(Stdio::piped())
        .output()
        .expect("the binary runs");
    assert!(!output.status.success());
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(errors.contains("could not be written"), "{errors}");
}

#[test]
fn a_wrong_document_cannot_write_to_the_terminal_and_the_gap_gets_past_it() {
    let data = directory("control");
    std::fs::create_dir_all(data.join("recordings")).expect("directory");
    std::fs::write(
        data.join("recordings/default.toml"),
        "schema = 1\n\"\\u001b[31mred\" = 1\n",
    )
    .expect("write");
    let errors = failed(&data, &[]);
    assert!(errors.contains("--gap"), "{errors}");
    assert!(!errors.contains('\u{1b}'), "{errors:?}");
    assert_eq!(points(&run(&data, &["--gap", "20"])), 4);
}
