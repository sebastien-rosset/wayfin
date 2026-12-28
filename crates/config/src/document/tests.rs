//! Tests for SPEC-0077, criteria 1 to 3: documents of declared fields.

use proptest::prelude::*;

use super::*;

fn any_text(_: &str) -> bool {
    true
}

fn no_digits(text: &str) -> bool {
    !text.bytes().any(|b| b.is_ascii_digit())
}

const fn field(name: &'static str, kind: Kind, required: bool, default: Option<Literal>) -> Field {
    Field {
        name,
        kind,
        required,
        default,
        description: "A test.",
    }
}

const TEXT: Kind = Kind::Text {
    pattern: ".*",
    check: any_text,
};

const THING: DocumentType = DocumentType {
    title: "thing",
    fields: &[
        field("kind", Kind::Choice(&["a", "b"]), true, None),
        field(
            "count",
            Kind::Integer { min: 1, max: 9 },
            false,
            Some(Literal::Integer(3)),
        ),
        field(
            "words",
            Kind::List {
                pattern: "^[^0-9]*$",
                check: no_digits,
                max: 2,
            },
            false,
            None,
        ),
        field("label", TEXT, false, None),
    ],
    tables: &[TableField {
        name: "part",
        fields: &[field("name", TEXT, true, None)],
        max: 2,
        single: false,
        description: "Parts.",
    }],
};

fn problems(text: &str) -> Vec<String> {
    THING.parse(text).expect_err(text)
}

#[test]
fn a_good_document_gives_its_values_and_defaults() {
    let document = THING
        .parse("schema = 1\nkind = \"a\"\nwords = [\"x\", \"y\"]\n[[part]]\nname = \"p\"\n")
        .expect("good");
    assert_eq!(document.fields.text("kind"), Some("a"));
    assert_eq!(document.fields.integer("count"), Some(3));
    assert_eq!(
        document.fields.list("words"),
        Some(&["x".to_owned(), "y".to_owned()][..])
    );
    assert_eq!(document.fields.text("label"), None);
    assert_eq!(document.table("part").len(), 1);
    assert_eq!(document.table("part")[0].text("name"), Some("p"));
    assert!(document.table("none").is_empty());
}

#[test]
fn every_kind_of_value_is_read_and_the_given_fields_are_said() {
    const OTHER: DocumentType = DocumentType {
        title: "other",
        fields: &[
            field("flag", Kind::Bool, false, None),
            field(
                "count",
                Kind::Integer { min: 0, max: 9 },
                false,
                Some(Literal::Integer(1)),
            ),
            field(
                "depth",
                Kind::Number {
                    unit: "m",
                    min: 0.0,
                    max: 9.0,
                },
                false,
                None,
            ),
        ],
        tables: &[],
    };
    let document = OTHER
        .parse("schema = 1\nflag = true\ndepth = 2.5\n")
        .expect("good");
    assert_eq!(document.fields.yes("flag"), Some(true));
    assert_eq!(document.fields.given(), ["flag", "depth"]);
    let document = OTHER.parse("schema = 1\ncount = 4\n").expect("good");
    assert_eq!(document.fields.integer("count"), Some(4));
    assert_eq!(document.fields.yes("flag"), None);
    let schema = OTHER.schema();
    assert!(schema.contains("\"x-unit\": \"m\""), "{schema}");
}

#[test]
fn each_problem_names_its_field_and_refuses_the_document() {
    let cases = [
        ("schema = 1\n", "kind"),
        ("kind = \"a\"\n", "schema"),
        ("schema = 2\nkind = \"a\"\n", "schema"),
        ("schema = 1\nkind = \"c\"\n", "kind"),
        ("schema = 1\nkind = 1\n", "kind"),
        ("schema = 1\nkind = \"a\"\ncount = 10\n", "count"),
        ("schema = 1\nkind = \"a\"\nwords = [\"1\"]\n", "words"),
        (
            "schema = 1\nkind = \"a\"\nwords = [\"x\", \"y\", \"z\"]\n",
            "words",
        ),
        ("schema = 1\nkind = \"a\"\nwords = [1]\n", "words"),
        ("schema = 1\nkind = \"a\"\nwords = \"x\"\n", "words"),
        ("schema = 1\nkind = \"a\"\nhull = \"blue\"\n", "hull"),
        ("schema = 1\nkind = \"a\"\n[hull]\n", "hull"),
        ("schema = 1\nkind = \"a\"\npart = 1\n", "part"),
        ("schema = 1\nkind = \"a\"\n[[part]]\n", "part.1.name"),
        (
            "schema = 1\nkind = \"a\"\n[[part]]\nname = \"p\"\nsize = 1\n",
            "part.1.size",
        ),
        (
            "schema = 1\nkind = \"a\"\n[[part]]\nname = \"p\"\n[[part]]\nname = \"q\"\n[[part]]\nname = \"r\"\n",
            "part",
        ),
    ];
    for (text, named) in cases {
        let found = problems(text);
        assert_eq!(found.len(), 1, "{text}: {found:?}");
        assert!(
            found[0].starts_with(&format!("{named}: ")),
            "{text}: {found:?}"
        );
    }
    assert_eq!(problems("kind = \n").len(), 1);
}

#[test]
fn the_schema_says_the_fields_and_which_are_required() {
    let schema = THING.schema();
    for part in [
        "\"title\": \"thing\"",
        "\"required\": [\"schema\", \"kind\"]",
        "\"enum\": [\"a\", \"b\"]",
        "\"maxItems\": 2",
        "\"default\": 3",
        "\"part\"",
        "\"additionalProperties\": false",
    ] {
        assert!(schema.contains(part), "{part} not in {schema}");
    }
}

proptest! {
    #[test]
    fn any_text_is_read_without_a_panic(text in ".*") {
        let _ = THING.parse(&text);
    }
}
