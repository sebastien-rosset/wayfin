//! SPEC-0250, criteria 1 to 3: entries made of declarations, and what is wrong with a bad one.

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use super::*;
use crate::document::{DocumentType, Field, TableField};
use crate::{Applies, Definition, Kind, Literal};

const DEPTH: Kind = Kind::Number {
    unit: "m",
    min: 0.5,
    max: 100.0,
};

const fn field(name: &'static str, doc: Doc) -> Field {
    Field {
        name,
        kind: DEPTH,
        required: false,
        default: Some(Literal::Number(2.0)),
        description: "A depth.",
        doc,
    }
}

const THING: DocumentType = DocumentType {
    title: "thing",
    fields: &[
        field("keel", Doc::new("depths", "Deeper keeps off more.")),
        field("mast", Doc::new("heights", "Higher keeps off more.")),
        field(
            "draft",
            Doc::new("depths", "The boat's.").safer(Safer::Larger),
        ),
    ],
    tables: &[TableField {
        name: "night",
        fields: &[field(
            "keel",
            Doc::new("depths", "At night.").usual(Literal::Number(3.0)),
        )],
        max: 1,
        single: true,
        description: "At night.",
    }],
};

// Criteria 1 and 3.
#[test]
fn a_document_has_one_entry_for_each_field_by_topic_and_declaration() {
    let entries = document("thing", &THING);
    let names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(names, ["keel", "draft", "night.keel", "mast"]);
    let draft = &entries[1];
    assert_eq!((draft.kind, draft.topic), ("thing", "depths"));
    assert_eq!((draft.summary, draft.details), ("A depth.", "The boat's."));
    assert_eq!(draft.default, Some(Literal::Number(2.0)));
    assert_eq!(
        (draft.safer, draft.required, draft.applies),
        (Safer::Larger, false, None)
    );
    assert!(matches!(draft.value, Kind::Number { unit: "m", .. }));
    // Standard's value in a table, where it is not what reading takes for a missing field.
    assert_eq!(entries[2].default, Some(Literal::Number(3.0)));
}

// Criteria 1 and 3.
#[test]
fn a_setting_says_when_a_change_applies() {
    let entries = settings(&[Definition {
        key: "a.depth",
        kind: DEPTH,
        default: None,
        applies: Applies::AfterRestart,
        description: "A depth.",
        doc: Doc::new("depths", "Words.").absent("none"),
    }]);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].applies, Some(Applies::AfterRestart));
    assert_eq!((entries[0].kind, entries[0].absent), ("settings", "none"));
    assert_eq!(check(&entries), Vec::<String>::new());
}

// Criterion 2.
#[test]
fn a_bad_entry_is_named() {
    let good = document("thing", &THING);
    assert_eq!(check(&good), Vec::<String>::new());
    let long: &'static str = Box::leak("x".repeat(101).into_boxed_str());
    let breaks: [fn(&mut Entry, &'static str); 6] = [
        |e, _| e.topic = "",
        |e, _| e.summary = "",
        |e, _| e.details = "",
        |e, long| e.summary = long,
        |e, _| e.summary = "two\nlines",
        |e, _| e.related = &["nothing"],
    ];
    for spoil in breaks {
        let mut entries = good.clone();
        spoil(&mut entries[1], long);
        let problems = check(&entries);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].starts_with("thing draft:"), "{problems:?}");
    }
    // Nothing stated and no words for that.
    let mut entries = good.clone();
    entries[1].default = None;
    assert_eq!(check(&entries).len(), 1);
    // The same name twice.
    let mut entries = good.clone();
    entries.push(good[0].clone());
    assert_eq!(check(&entries).len(), 1);
}

// Criterion 7.
#[test]
fn the_markdown_holds_every_part_of_an_entry() {
    let text = markdown("thing", &document("thing", &THING));
    for part in [
        "# thing",
        "## depths",
        "## heights",
        "### `night.keel`",
        "A depth.",
        "Deeper keeps off more.",
        "0.5 to 100 m",
        "Default: 2",
        "Safer: larger",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
}

// Criterion 3: what the entry says is what reading takes.
#[test]
fn reading_takes_the_limits_and_default_of_the_entry() {
    let read = |line: &str| THING.parse(&format!("schema = 1\n{line}"));
    for good in ["keel = 0.5", "keel = 100.0"] {
        assert!(read(good).is_ok(), "{good}");
    }
    for bad in ["keel = 0.4", "keel = 100.1"] {
        assert!(read(bad).is_err(), "{bad}");
    }
    assert_eq!(read("").unwrap().fields.number("keel"), Some(2.0));
}
