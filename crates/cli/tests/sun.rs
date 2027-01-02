//! SPEC-0304: the sun command of the headless binary.

#![allow(clippy::expect_used)]

use std::process::{Command, Stdio};

fn run(arguments: &[&str]) -> (bool, String, String) {
    let data = std::env::temp_dir().join(format!(
        "cli-sun-{}-{}",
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

// SPEC-0304, criterion 8
#[test]
fn the_tool_lists_the_light_and_the_events() {
    let (success, out, errors) = run(&["sun", "47.6", "-122.33", "2027-06-21T08:00Z"]);
    assert!(success, "{errors}");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 9, "{out}");
    assert!(lines[0].contains("2027-06-21T08:00") && lines[0].contains("night"));
    for (line, event) in lines[1..].iter().zip([
        "astronomical dawn",
        "nautical dawn",
        "civil dawn",
        "sunrise",
        "sunset",
        "civil dusk",
        "nautical dusk",
        "astronomical dusk",
    ]) {
        assert!(line.contains(event), "{out}");
    }

    let (success, out, _) = run(&[
        "sun",
        "47.6",
        "-122.33",
        "2027-06-21T08:00Z",
        "--hours",
        "4",
    ]);
    assert!(success && out.lines().count() == 4, "{out}");
    let (success, out, _) = run(&["sun", "47.6", "-122.33"]);
    // A day has up to eight events here, and one more or less when one is at an end; in June the
    // astronomical two are close together but there.
    assert!(success && (8..=10).contains(&out.lines().count()), "{out}");

    let (success, _, errors) = run(&["sun", "47.6", "-122.33", "--hours", "9000"]);
    assert!(!success && errors.contains("366"), "{errors}");
    for arguments in [
        &["sun"][..],
        &["sun", "91", "0"],
        &["sun", "0", "0", "--hours", "-1"],
        &["sun", "0", "0", "2027-06-21T00:00Z", "2027-06-22T00:00Z"],
    ] {
        let (success, _, errors) = run(arguments);
        assert!(!success && errors.contains("usage"), "{errors}");
    }
}
