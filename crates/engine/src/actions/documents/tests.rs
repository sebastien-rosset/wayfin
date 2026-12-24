//! Tests for SPEC-0101: rule documents.

use std::collections::BTreeMap;

use navcore::actions::{Action, DEFAULT_URGENT, DEFAULT_WARNING, SubjectKind, default_on};
use navcore::alerts::{Change, Priority};

use super::*;

// Criterion 1.
#[test]
fn a_rule_document_is_read() {
    let rule = read(
        "buzzer",
        r#"
schema = 1
name = "Cockpit buzzer"
priorities = ["emergency", "alarm"]
kinds = ["source."]
subjects = ["own-vessel", "source"]
on = ["raised", "silence ended"]
action = "command"
command = ["/usr/local/bin/buzzer", "on"]
repeat = 5
"#,
    )
    .expect("a rule");
    assert_eq!(rule.label, "Cockpit buzzer");
    assert!(rule.enabled);
    assert_eq!(
        rule.priorities,
        Some(vec![Priority::Emergency, Priority::Alarm])
    );
    assert_eq!(rule.kinds, Some(vec!["source.".to_owned()]));
    assert_eq!(
        rule.subjects,
        Some(vec![SubjectKind::OwnVessel, SubjectKind::Source])
    );
    assert_eq!(rule.on, [Change::Raised, Change::SilenceEnded]);
    assert_eq!(
        rule.action,
        Action::Command(vec!["/usr/local/bin/buzzer".to_owned(), "on".to_owned()])
    );
    assert_eq!(rule.repeat, Some(Duration::from_secs(5)));
    let rule = read("plain", "schema = 1\naction = \"sound\"\n").expect("a rule");
    assert_eq!((rule.label.as_str(), rule.on), ("plain", default_on()));
    assert_eq!(
        (rule.priorities, rule.kinds, rule.subjects, rule.repeat),
        (None, None, None, None)
    );
}

#[test]
fn what_is_wrong_is_reported() {
    for (text, field) in [
        ("action = \"shout\"", "action"),
        ("name = \"x\"", "action"),
        ("action = \"sound\"\ncolour = \"red\"", "colour"),
        ("action = \"sound\"\nrepeat = 1", "repeat"),
        ("action = \"sound\"\npriorities = [\"loud\"]", "priorities"),
        ("action = \"sound\"\non = [\"sometimes\"]", "on"),
        ("action = \"sound\"\ncommand = [\"x\"]", "command"),
        ("action = \"command\"", "command"),
        ("action = \"command\"\ncommand = []", "command"),
        ("action = \"sound\"\nkinds = [\"Source.\"]", "kinds"),
        ("action = \"sound\"\nkinds = [\"\"]", "kinds"),
    ] {
        let found = read("r", &format!("schema = 1\n{text}\n")).expect_err(text);
        assert!(found.iter().any(|p| p.contains(field)), "{text}: {found:?}");
    }
}

fn reading(files: &[(&str, &str)]) -> Reading {
    files
        .iter()
        .map(|&(id, text)| (id.to_owned(), Ok(text.to_owned())))
        .collect::<BTreeMap<_, _>>()
}

// Criterion 4.
#[test]
fn a_file_replaces_the_built_in_rule_of_its_id() {
    let ids = |update: &Update| {
        update
            .rules
            .iter()
            .map(|r| r.id.clone())
            .collect::<Vec<_>>()
    };
    let mut files = Files::default();
    let update = files.update(Reading::new());
    assert_eq!(ids(&update), [DEFAULT_URGENT, DEFAULT_WARNING]);
    let off = "schema = 1\naction = \"sound\"\nenabled = false\n";
    let mut files = Files::default();
    let update = files.update(reading(&[(DEFAULT_URGENT, off), ("zz", off)]));
    assert_eq!(ids(&update), [DEFAULT_URGENT, DEFAULT_WARNING, "zz"]);
    assert!(!update.rules[0].enabled);
    // A wrong file leaves the built-in rule.
    let mut files = Files::default();
    let update = files.update(reading(&[(DEFAULT_URGENT, "nonsense")]));
    assert_eq!(ids(&update), [DEFAULT_URGENT, DEFAULT_WARNING]);
    assert!(update.rules[0].enabled);
    assert!(update.problems[0].starts_with("actions/default-urgent.toml: "));
}

#[test]
fn a_file_name_that_is_no_id_is_refused() {
    let text = "schema = 1\naction = \"sound\"\n";
    for id in ["a-b_9", &"x".repeat(32)] {
        assert!(read(id, text).is_ok(), "{id}");
    }
    for id in ["", "a b", "a.b", &"x".repeat(33)] {
        assert!(read(id, text).is_err(), "{id}");
    }
}
