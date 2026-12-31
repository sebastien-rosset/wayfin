//! SPEC-0250, criterion 6: `describe`.

#![allow(clippy::expect_used)]

use std::process::{Command, Output};

fn describe(words: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_engine"))
        .arg("describe")
        .args(words)
        .output()
        .expect("run")
}

fn said(words: &[&str]) -> String {
    let output = describe(words);
    assert!(output.status.success(), "{words:?}: {output:?}");
    String::from_utf8(output.stdout).expect("text")
}

#[test]
fn each_form_prints_what_it_says() {
    let kinds = said(&[]);
    assert!(
        kinds.lines().any(|line| line == "routing-profile"),
        "{kinds}"
    );
    let listed = said(&["routing-profile"]);
    assert!(listed.contains("minimum.land"), "{listed}");
    assert!(listed.contains("The clearance from land"), "{listed}");
    let entry = said(&["routing-profile", "land"]);
    for part in [
        "routing-profile land",
        "1 to 3704 m",
        "Default: 50",
        "Safer: larger",
    ] {
        assert!(entry.contains(part), "{part}: {entry}");
    }
    assert!(listed.lines().any(|line| line == "clearances:"), "{listed}");
    // Without regard to case, and in the details too: "among" is in no name or summary.
    let found = said(&["find", "AMONG"]);
    assert!(found.contains("settings vessel.mmsi"), "{found}");
}

#[test]
fn an_unknown_kind_or_name_fails_and_is_named() {
    for (words, named) in [
        (&["nothing"][..], "nothing"),
        (&["routing-profile", "lnd"][..], "lnd"),
        (&["find"][..], "find"),
    ] {
        let output = describe(words);
        assert!(!output.status.success(), "{words:?}");
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(error.contains(named), "{words:?}: {error}");
    }
}
