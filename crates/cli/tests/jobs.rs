//! SPEC-0263: the job commands of the headless binary.

#![allow(clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn run(data: &Path, arguments: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_engine"))
        .arg("--data-dir")
        .arg(data)
        .args(arguments)
        .stdin(Stdio::null())
        .output()
        .expect("the binary runs");
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    (output.status.success(), text)
}

fn done(data: &Path, arguments: &[&str]) -> String {
    let (success, text) = run(data, arguments);
    assert!(success, "{arguments:?}: {text}");
    text
}

// SPEC-0263, criteria 11 and 12
#[test]
fn jobs_are_added_listed_paused_resumed_and_cancelled() {
    let data = std::env::temp_dir().join(format!("cli-jobs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).expect("directory");
    let data: PathBuf = data;
    let added = done(
        &data,
        &[
            "job",
            "add",
            "--every",
            "6",
            "--priority",
            "2",
            "forecast",
            "47",
            "-124",
            "49",
            "-122",
            "--model",
            "hrrr",
        ],
    );
    assert_eq!(added, "job 1 added\n");
    let listed = done(&data, &["jobs"]);
    assert_eq!(
        listed,
        "1 waiting, priority 2, every 6 h: hrrr forecast 47 -124 49 -122\n"
    );
    done(&data, &["job", "pause", "1"]);
    assert!(done(&data, &["jobs"]).starts_with("1 paused,"));
    assert_eq!(done(&data, &["job", "run"]), "0 jobs run\n");
    done(&data, &["job", "resume", "1"]);
    assert!(done(&data, &["jobs"]).starts_with("1 waiting,"));
    let newer = [
        "job",
        "add",
        "--replace",
        "1",
        "forecast",
        "47",
        "-124",
        "49",
        "-122",
        "--model",
        "gfs",
    ];
    assert_eq!(done(&data, &newer), "job 2 added\n");
    let listed = done(&data, &["jobs"]);
    assert_eq!(
        listed,
        "2 waiting, priority 0: gfs forecast 47 -124 49 -122\n"
    );
    done(&data, &["job", "cancel", "2"]);
    assert_eq!(done(&data, &["jobs"]), "");
    let (success, text) = run(&data, &["job", "cancel", "1"]);
    assert!(!success && text.contains("no job has the id 1"), "{text}");
    let (success, _) = run(&data, &["job", "add", "forecast", "47"]);
    assert!(!success);
    let _ = std::fs::remove_dir_all(&data);
}
