//! Tests for SPEC-0110, criteria 7 and 10.

use super::*;

fn reading(files: &[(&str, &str)]) -> Reading {
    files
        .iter()
        .map(|(name, text)| ((*name).to_owned(), Ok((*text).to_owned())))
        .collect()
}

const GOOD: &str = "schema = 1\npath = \"environment.depth.belowKeel\"\nbelow = 3\n";

#[test]
fn a_limit_with_its_defaults() {
    let limit = read("shallow", GOOD).expect("good");
    assert_eq!(limit.bound, Bound::Below(3.0));
    assert_eq!(limit.priority, Priority::Alarm);
    assert_eq!(limit.delay, Duration::from_secs(5));
    assert_eq!((limit.margin, limit.magnitude), (0.0, false));
}

// Criterion 7.
#[test]
fn what_is_wrong_is_named() {
    for bad in [
        "schema = 1\npath = \"a.b\"\n",
        "schema = 1\npath = \"a.b\"\nbelow = 1\nabove = 2\n",
        "schema = 1\npath = \"a b\"\nbelow = 1\n",
        "schema = 1\npath = \"a.b\"\nbelow = nan\n",
        "schema = 1\npath = \"a.b\"\nabove = inf\n",
        "schema = 1\npath = \"a.b\"\nabove = 1\ndelay = 601\n",
    ] {
        let mut files = Files::default();
        let update = files.update(reading(&[("x", bad)]));
        assert_eq!(update.limits, [], "{bad}");
        assert!(update.problems[0].starts_with("limits/x.toml: "), "{bad}");
        assert_eq!(update.unread, ["x"], "{bad}");
    }
}

#[test]
fn a_document_that_can_no_longer_be_read_leaves_the_limit_running() {
    let mut files = Files::default();
    files.update(reading(&[("x", GOOD)]));
    let broken = reading(&[("x", "not toml [")]);
    files.update(broken.clone());
    let update = files.update(broken);
    assert_eq!(update.limits.len(), 1);
    assert_eq!(update.unread, [] as [&str; 0]);
    assert!(update.problems.len() <= 1);
}

// Criterion 10.
#[test]
fn the_first_64_by_name_run() {
    let names: Vec<String> = (0..65).map(|n| format!("l{n:02}")).collect();
    let files: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), GOOD)).collect();
    let update = Files::default().update(reading(&files));
    assert_eq!(update.limits.len(), 64);
    assert!(update.problems[0].contains("l64"));
}

#[test]
fn a_limit_with_what_is_not_the_default() {
    for (word, priority) in [
        ("warning", Priority::Warning),
        ("caution", Priority::Caution),
    ] {
        let text = format!("schema = 1\npath = \"a.b\"\nabove = 9\npriority = \"{word}\"\n");
        let limit = read("hot", &text).expect("good");
        assert_eq!((limit.bound, limit.priority), (Bound::Above(9.0), priority));
    }
}
