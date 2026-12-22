//! Tests for SPEC-0051, criterion 12 (and criterion 3, nothing started): the headless binary.

#![allow(clippy::expect_used, clippy::panic)]

use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use ingest::nmea0183::checksum;

const RMC: &str = "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W";
const DPT: &str = "SDDPT,10.5,0.5";

fn timed(seconds: u64, body: &str) -> String {
    let tag = format!("c:{seconds}");
    format!(
        "\\{tag}*{:02X}\\${body}*{:02X}\r\n",
        checksum(&tag),
        checksum(body)
    )
}

fn temp_log(name: &str, text: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("binary-{}-{name}.log", std::process::id()));
    std::fs::write(&path, text).expect("write the log");
    path
}

/// Runs the binary to its end, or kills it after `limit`; gives the status, stdout and stderr.
fn run(arguments: &[String], limit: Duration) -> (ExitStatus, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_engine"))
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary starts");
    let drain = |mut pipe: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut text = String::new();
            let _ = pipe.read_to_string(&mut text);
            text
        })
    };
    let out = drain(Box::new(child.stdout.take().expect("stdout")));
    let err = drain(Box::new(child.stderr.take().expect("stderr")));
    let deadline = Instant::now() + limit;
    let status = loop {
        if let Some(status) = child.try_wait().expect("wait") {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the binary did not exit within {limit:?}");
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    (
        status,
        out.join().expect("stdout"),
        err.join().expect("stderr"),
    )
}

/// The last thing printed about a path.
fn last<'a>(output: &'a str, path: &str) -> &'a str {
    output
        .lines()
        .rfind(|l| l.contains(path))
        .unwrap_or_else(|| panic!("no line for {path} in:\n{output}"))
}

#[test]
fn a_log_is_printed_with_path_value_unit_source_and_age_and_the_binary_exits() {
    let log = temp_log("live", &timed(1_700_000_000, RMC));
    let argument = format!("trip=log:{}", log.display());
    let (status, output, errors) = run(&[argument], Duration::from_secs(10));
    assert!(status.success(), "{errors}");

    let position = last(&output, "navigation.position");
    assert!(position.contains("48.1"), "{position}");
    assert!(position.contains("11.5"), "{position}");
    let speed = last(&output, "navigation.speedOverGround");
    // 22.4 knots in metres per second.
    assert!(speed.contains("11.5"), "{speed}");
    assert!(speed.contains("m/s"), "{speed}");
    for line in [position, speed] {
        assert!(line.contains("nmea0183:trip:GPRMC"), "{line}");
        assert!(line.contains("age"), "{line}");
        assert!(!line.contains("stale"), "{line}");
    }
    let _ = std::fs::remove_file(log);
}

#[test]
fn a_value_that_went_stale_is_marked_stale() {
    // The position times out after 5 s; the replay runs at the recorded speed.
    let text = timed(1_700_000_000, RMC) + &timed(1_700_000_006, DPT);
    let log = temp_log("stale", &text);
    let argument = format!("trip=log:{}", log.display());
    let (status, output, errors) = run(&[argument], Duration::from_secs(20));
    assert!(status.success(), "{errors}");
    let position = last(&output, "navigation.position");
    assert!(position.contains("stale"), "{position}");
    let depth = last(&output, "environment.depth.belowTransducer");
    assert!(depth.contains("nmea0183:trip:SDDPT"), "{depth}");
    assert!(!depth.contains("stale"), "{depth}");
    let _ = std::fs::remove_file(log);
}

#[test]
fn a_bad_argument_is_named_and_the_binary_fails_without_output() {
    let log = temp_log("bad", &timed(1_700_000_000, RMC));
    let good = format!("trip=log:{}", log.display());
    let bad = "nope=ftp:somewhere".to_owned();
    let (status, output, errors) = run(&[good, bad.clone()], Duration::from_secs(10));
    assert!(!status.success());
    assert!(errors.contains(&bad), "{errors}");
    assert!(!output.contains("navigation."), "{output}");
    let _ = std::fs::remove_file(log);
}

#[test]
fn a_value_its_source_calls_void_is_not_printed_as_live() {
    let text = timed(1_700_000_000, RMC) + &timed(1_700_000_001, "GPRMC,123520,V,,,,,,,230394,,");
    let log = temp_log("void", &text);
    let argument = format!("trip=log:{}", log.display());
    let (status, output, errors) = run(&[argument], Duration::from_secs(10));
    assert!(status.success(), "{errors}");
    let position = last(&output, "navigation.position");
    assert!(position.contains("no valid data"), "{position}");
    let _ = std::fs::remove_file(log);
}

#[test]
fn a_closed_output_ends_the_binary_without_a_panic() {
    let log = temp_log("closed", &timed(1_700_000_000, RMC));
    let mut child = Command::new(env!("CARGO_BIN_EXE_engine"))
        .arg(format!("trip=log:{}", log.display()))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary starts");
    drop(child.stdout.take());
    let output = child.wait_with_output().expect("wait");
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{errors}");
    assert!(!errors.contains("panicked"), "{errors}");
    let _ = std::fs::remove_file(log);
}

#[cfg(unix)]
#[test]
fn an_argument_that_is_not_text_is_refused_without_a_panic() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let output = Command::new(env!("CARGO_BIN_EXE_engine"))
        .arg(OsStr::from_bytes(b"a=log:\xff"))
        .output()
        .expect("the binary runs");
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{errors}");
    assert!(errors.contains("a=log:"), "{errors}");
}
