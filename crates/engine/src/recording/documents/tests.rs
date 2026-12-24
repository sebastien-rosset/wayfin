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

#[test]
fn the_defaults_of_a_track() {
    let recording = good("s", "detail = \"track\"\nformat = \"csv\"");
    assert_eq!(recording.label, "s");
    assert!(recording.enabled);
    assert_eq!(recording.connections, None);
    assert_eq!(recording.segment, Duration::from_secs(3600));
    assert_eq!(recording.limit, 1_000_000_000);
    let Detail::Track { interval, paths } = recording.detail else {
        panic!("a track");
    };
    assert_eq!(interval, Duration::from_secs(10));
    assert_eq!(paths, default_paths());
    assert!(paths.iter().any(|p| p == "navigation.position"));
}

#[test]
fn every_field_of_a_full_recording() {
    let recording = good(
        "f",
        "name = \"All\"\ndetail = \"full\"\nformat = \"candump\"\nenabled = false\n\
         connections = [\"a\", \"b\"]\nsegment = 60\nlimit = 10_000_000",
    );
    assert_eq!(recording.label, "All");
    assert!(!recording.enabled);
    assert_eq!(recording.detail, Detail::Candump);
    assert_eq!(
        recording.connections,
        Some(vec!["a".to_owned(), "b".to_owned()])
    );
    assert_eq!(recording.segment, Duration::from_secs(60));
    assert_eq!(recording.limit, 10_000_000);
    assert_eq!(
        good("n", "detail = \"full\"\nformat = \"nmea0183\"").detail,
        Detail::Nmea0183
    );
}

#[test]
fn what_is_wrong_is_named() {
    for (body, field) in [
        ("format = \"csv\"", "detail"),
        ("detail = \"track\"", "format"),
        ("detail = \"track\"\nformat = \"candump\"", "format"),
        ("detail = \"full\"\nformat = \"csv\"", "format"),
        (
            "detail = \"full\"\nformat = \"candump\"\ninterval = 5",
            "interval",
        ),
        (
            "detail = \"full\"\nformat = \"candump\"\npaths = []",
            "paths",
        ),
        (
            "detail = \"track\"\nformat = \"csv\"\ninterval = 0",
            "interval",
        ),
        (
            "detail = \"track\"\nformat = \"csv\"\npaths = [\"a b\"]",
            "paths",
        ),
        (
            "detail = \"track\"\nformat = \"csv\"\nsegment = 59",
            "segment",
        ),
        (
            "detail = \"track\"\nformat = \"csv\"\nlimit = 9_999_999",
            "limit",
        ),
        ("detail = \"track\"\nformat = \"csv\"\ncolour = 1", "colour"),
    ] {
        let found = problems(body);
        assert!(found.contains(field), "{body}: {found}");
    }
}

#[test]
fn with_no_file_the_default_recording_runs() {
    let update = Files::default().update(Reading::new(), &[]);
    assert_eq!(update.recordings, [default_recording()]);
    let default = default_recording();
    assert_eq!(default.id, "default");
    assert!(default.enabled);
    assert!(matches!(default.detail, Detail::Track { interval, .. } if interval.as_secs() == 10));
}

#[test]
fn a_file_named_default_replaces_the_built_in_one() {
    let update = Files::default().update(
        reading(&[(
            "default",
            "detail = \"track\"\nformat = \"csv\"\nenabled = false",
        )]),
        &[],
    );
    assert_eq!(update.recordings.len(), 1);
    assert!(!update.recordings[0].enabled);
}

#[test]
fn other_recordings_run_beside_the_default() {
    let update = Files::default().update(
        reading(&[("all", "detail = \"full\"\nformat = \"candump\"")]),
        &[],
    );
    let ids: Vec<&str> = update.recordings.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["all", "default"]);
}

#[test]
fn a_wrong_file_leaves_the_recording_as_last_applied() {
    let mut files = Files::default();
    let good = "detail = \"full\"\nformat = \"candump\"";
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
    let body = "detail = \"full\"\nformat = \"candump\"\nconnections = [\"gps\", \"nope\"]";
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
    let body = "schema = 1\ndetail = \"full\"\nformat = \"candump\"";
    for id in ["a", "A-b_2", "abcdefghijklmnopqrstuvwxyz012345"] {
        assert!(read(id, body).is_ok(), "{id}");
    }
    for id in ["", "a b", "a.b", "abcdefghijklmnopqrstuvwxyz0123456"] {
        assert!(read(id, body).is_err(), "{id}");
    }
}

// SPEC-0102, criterion 1.
#[test]
fn full_recordings_are_compressed_and_tracks_are_not_unless_said() {
    let full = "detail = \"full\"\nformat = \"candump\"";
    let track = "detail = \"track\"\nformat = \"csv\"";
    assert!(good("a", full).compress);
    assert!(!good("a", track).compress);
    assert!(!good("a", &format!("{full}\ncompress = false")).compress);
    assert!(good("a", &format!("{track}\ncompress = true")).compress);
    assert!(!default_recording().compress);
}

#[test]
fn a_track_always_records_the_position() {
    let paths = |body: &str| {
        let recording = good(
            "t",
            &format!("detail = \"track\"\nformat = \"csv\"\n{body}"),
        );
        let Detail::Track { paths, .. } = recording.detail else {
            panic!("a track");
        };
        paths
    };
    assert_eq!(
        paths("paths = [\"environment.depth.belowTransducer\"]"),
        ["navigation.position", "environment.depth.belowTransducer"]
    );
    assert_eq!(
        paths("paths = [\"navigation.speedOverGround\", \"navigation.position\"]"),
        ["navigation.speedOverGround", "navigation.position"]
    );
    assert_eq!(paths("paths = []"), ["navigation.position"]);
    let found = problems("detail = \"summary\"\nformat = \"csv\"");
    assert!(found.contains("detail"), "{found}");
}
