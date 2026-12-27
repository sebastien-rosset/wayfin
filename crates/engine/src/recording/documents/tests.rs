//! Tests for SPEC-0095, criteria 1 and 12.

use std::time::Duration;

use super::*;

fn good(id: &str, body: &str) -> Recording {
    read(id, &format!("schema = 1\n{body}\n")).expect("a recording")
}

fn problems(body: &str) -> String {
    read("r", &format!("schema = 1\n{body}\n"))
        .expect_err("refused")
        .join("\n")
}

fn reading(files: &[(&str, &str)]) -> Reading {
    files
        .iter()
        .map(|&(id, body)| (id.to_owned(), Ok(format!("schema = 1\n{body}\n"))))
        .collect()
}

// SPEC-0095 criterion 1 and SPEC-0102 criterion 1.
#[test]
fn the_defaults() {
    let recording = good("s", "format = \"candump\"");
    assert_eq!(recording.label, "s");
    assert!(recording.enabled);
    assert!(recording.compress);
    assert_eq!(recording.connections, None);
    assert_eq!(recording.segment, Duration::from_secs(3600));
    assert_eq!(recording.limit, 1_000_000_000);
    assert!(!good("s", "format = \"candump\"\ncompress = false").compress);
}

#[test]
fn every_field_of_a_full_recording() {
    let recording = good(
        "f",
        "name = \"All\"\nformat = \"candump\"\nenabled = false\n\
         connections = [\"a\", \"b\"]\nsegment = 60\nlimit = 10_000_000",
    );
    assert_eq!(recording.label, "All");
    assert!(!recording.enabled);
    assert_eq!(recording.format, Format::Candump);
    assert_eq!(
        recording.connections,
        Some(vec!["a".to_owned(), "b".to_owned()])
    );
    assert_eq!(recording.segment, Duration::from_secs(60));
    assert_eq!(recording.limit, 10_000_000);
    assert_eq!(good("n", "format = \"nmea0183\"").format, Format::Nmea0183);
}

// SPEC-0167, criterion 16: the fields of a track are wrong.
#[test]
fn what_is_wrong_is_named() {
    for (body, field) in [
        ("name = \"x\"", "format"),
        ("format = \"csv\"", "format"),
        ("format = \"candump\"\ndetail = \"full\"", "detail"),
        ("format = \"candump\"\ninterval = 5", "interval"),
        ("format = \"candump\"\npaths = []", "paths"),
        ("format = \"candump\"\nsegment = 59", "segment"),
        ("format = \"candump\"\nlimit = 9_999_999", "limit"),
        ("format = \"candump\"\ncolour = 1", "colour"),
    ] {
        let found = problems(body);
        assert!(found.contains(field), "{body}: {found}");
    }
}

#[test]
fn with_no_file_nothing_is_recorded() {
    let update = Files::default().update(Reading::new(), &[]);
    assert!(update.recordings.is_empty());
}

#[test]
fn a_wrong_file_leaves_the_recording_as_last_applied() {
    let mut files = Files::default();
    let good = "format = \"candump\"";
    files.update(reading(&[("all", good)]), &[]);
    files.update(reading(&[("all", "detail = 3")]), &[]);
    let update = files.update(reading(&[("all", "detail = 3")]), &[]);
    assert!(
        update
            .problems
            .iter()
            .any(|p| p.starts_with("recordings/all.toml: detail"))
    );
    assert!(update.recordings.iter().any(|r| r.id == "all"));
}

#[test]
fn a_connection_that_does_not_exist_is_reported_once() {
    let body = "format = \"candump\"\nconnections = [\"gps\", \"nope\"]";
    let mut files = Files::default();
    let update = files.update(reading(&[("all", body)]), &["gps".to_owned()]);
    assert_eq!(
        update.problems,
        ["recordings/all.toml: connections: there is no connection nope"]
    );
    assert!(update.recordings.iter().any(|r| r.id == "all"));
    let update = files.update(reading(&[("all", body)]), &["gps".to_owned()]);
    assert!(update.problems.is_empty());
}

#[test]
fn an_id_is_1_to_32_letters_digits_dashes_or_underscores() {
    let body = "schema = 1\nformat = \"candump\"";
    for id in ["a", "A-b_2", "abcdefghijklmnopqrstuvwxyz012345"] {
        assert!(read(id, body).is_ok(), "{id}");
    }
    for id in ["", "a b", "a.b", "abcdefghijklmnopqrstuvwxyz0123456"] {
        assert!(read(id, body).is_err(), "{id}");
    }
}
