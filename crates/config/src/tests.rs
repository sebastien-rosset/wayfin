//! Tests for SPEC-0076, criteria 1 to 3.

use proptest::prelude::*;

use super::*;

fn definition(key: &'static str, kind: Kind, default: Option<Literal>) -> Definition {
    Definition {
        key,
        kind,
        default,
        applies: Applies::AtOnce,
        description: "A \"test\".",
    }
}

fn lower(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_lowercase())
}

const WORD: Kind = Kind::Text {
    pattern: "^[a-z]+$",
    check: lower,
};
const COUNT: Kind = Kind::Integer { min: 1, max: 9 };
const DEPTH: Kind = Kind::Number {
    unit: "m",
    min: 0.5,
    max: 100.0,
};

fn registry() -> Registry {
    Registry::new([
        definition("a.flag", Kind::Bool, Some(Literal::Bool(false))),
        definition("a.count", COUNT, Some(Literal::Integer(3))),
        definition("b.depth", DEPTH, Some(Literal::Number(2.0))),
        definition("b.word", WORD, None),
    ])
    .expect("good definitions")
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|&(k, v)| (k.to_owned(), v.to_owned()))
        .collect()
}

fn saved(list: &[(&str, Value)]) -> Vec<(String, Value)> {
    list.iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect()
}

// Criterion 1.
#[test]
fn good_definitions_are_found_by_key_and_section() {
    let registry = registry();
    assert_eq!(registry.get("a.count").map(|d| d.key), Some("a.count"));
    assert!(registry.get("a.none").is_none());
    assert_eq!(registry.sections(), ["a", "b"]);
}

#[test]
fn bad_definitions_are_refused() {
    for key in [
        "flag", "a.", ".flag", "a..b", "a.b.", "A.flag", "a.Flag", "a.2", "a.fl ag", "a-b.flag",
        "a.schema",
    ] {
        let made = Registry::new([definition(key, Kind::Bool, None)]);
        assert!(made.is_err(), "{key}");
    }
    let twice = definition("a.flag", Kind::Bool, None);
    assert!(Registry::new([twice, twice]).is_err());
    let mut silent = twice;
    silent.description = "";
    assert!(Registry::new([silent]).is_err());
    for bad in [
        definition("a.count", COUNT, Some(Literal::Integer(10))),
        definition("a.count", COUNT, Some(Literal::Number(2.0))),
        definition("b.word", WORD, Some(Literal::Text("A"))),
    ] {
        assert!(Registry::new([bad]).is_err(), "{bad:?}");
    }
}

// Criterion 2.
#[test]
fn each_type_takes_its_limits_and_refuses_beyond_them() {
    let registry = registry();
    let taken: [(&str, &str, Value); 7] = [
        ("a.flag", "true", Value::Bool(true)),
        ("a.flag", "false", Value::Bool(false)),
        ("a.count", "1", Value::Integer(1)),
        ("a.count", "9", Value::Integer(9)),
        ("b.depth", "0.5", Value::Number(0.5)),
        ("b.depth", "100", Value::Number(100.0)),
        ("b.word", "tern", Value::Text("tern".to_owned())),
    ];
    for (key, text, value) in taken {
        let from_text = registry.resolve([], pairs(&[(key, text)])).expect(text);
        assert_eq!(from_text.get(key), Some((&value, Layer::Override)));
        let from_file = registry
            .resolve(saved(&[(key, value.clone())]), [])
            .expect(text);
        assert_eq!(from_file.get(key), Some((&value, Layer::Saved)));
    }
    for (key, text) in [
        ("a.flag", "yes"),
        ("a.count", "0"),
        ("a.count", "10"),
        ("a.count", "2.5"),
        ("b.depth", "0.4"),
        ("b.depth", "100.1"),
        ("b.depth", "NaN"),
        ("b.depth", "inf"),
        ("b.word", "Tern"),
    ] {
        assert!(
            registry.resolve([], pairs(&[(key, text)])).is_err(),
            "{key} {text}"
        );
    }
}

#[test]
fn a_whole_number_in_a_file_is_a_number_too() {
    let settings = registry()
        .resolve(saved(&[("b.depth", Value::Integer(3))]), [])
        .expect("settings");
    assert_eq!(
        settings.get("b.depth"),
        Some((&Value::Number(3.0), Layer::Saved))
    );
    assert!(settings.problems.is_empty());
}

// Criterion 3.
#[test]
fn the_last_layer_wins() {
    let settings = registry()
        .resolve(
            saved(&[
                ("a.count", Value::Integer(4)),
                ("a.flag", Value::Bool(true)),
            ]),
            pairs(&[("a.count", "5")]),
        )
        .expect("settings");
    assert_eq!(
        settings.get("a.count"),
        Some((&Value::Integer(5), Layer::Override))
    );
    assert_eq!(
        settings.get("a.flag"),
        Some((&Value::Bool(true), Layer::Saved))
    );
    assert_eq!(
        settings.get("b.depth"),
        Some((&Value::Number(2.0), Layer::Default))
    );
    assert_eq!(settings.get("b.word"), None);
    assert_eq!(settings.text("b.word"), None);
}

#[test]
fn a_bad_saved_value_is_a_problem_and_leaves_the_default() {
    let settings = registry()
        .resolve(
            saved(&[
                ("a.count", Value::Text("4".to_owned())),
                ("a.gone", Value::Bool(true)),
                ("b.word", Value::Text("tern".to_owned())),
            ]),
            [],
        )
        .expect("settings");
    assert_eq!(
        settings.get("a.count"),
        Some((&Value::Integer(3), Layer::Default))
    );
    assert_eq!(settings.text("b.word"), Some("tern"));
    assert_eq!(settings.problems.len(), 2, "{:?}", settings.problems);
    assert!(settings.problems[0].contains("a.count"));
    assert!(settings.problems[1].contains("a.gone"));
}

#[test]
fn an_unknown_or_repeated_override_is_an_error() {
    let registry = registry();
    assert!(registry.resolve([], pairs(&[("a.gone", "1")])).is_err());
    assert!(
        registry
            .resolve([], pairs(&[("a.count", "1"), ("a.count", "2")]))
            .is_err()
    );
}

#[test]
fn the_schema_says_the_type_limits_default_and_description() {
    let schema = registry().schema();
    for part in [
        "\"$schema\": \"https://json-schema.org/draft/2020-12/schema\"",
        "\"a.count\": {\"type\": \"integer\", \"minimum\": 1, \"maximum\": 9, \"default\": 3, ",
        "\"a.flag\": {\"type\": \"boolean\", \"default\": false, ",
        "\"b.depth\": {\"type\": \"number\", \"minimum\": 0.5, \"maximum\": 100, \"x-unit\": \"m\", \"default\": 2, ",
        "\"b.word\": {\"type\": \"string\", \"pattern\": \"^[a-z]+$\", ",
        "\"description\": \"A \\\"test\\\".\", \"x-applies\": \"at-once\"}",
        "\"additionalProperties\": false",
    ] {
        assert!(schema.contains(part), "{part}\n{schema}");
    }
}

proptest! {
    #[test]
    fn no_text_panics(key in "[ab]\\.(flag|count|depth|word)", text in ".{0,40}") {
        let _ = registry().resolve([], [(key, text)]);
    }
}

/// The text of a file: its values, what is not a single value, and text that is not TOML.
#[test]
fn file_text() {
    let found = parse_section(
        "a",
        "schema = 1\nflag = true\ncount = 4\ndepth = 1.5\nword = \"x\"\nlist = [1]\n",
    )
    .unwrap();
    let expected = [
        ("a.count", Value::Integer(4)),
        ("a.depth", Value::Number(1.5)),
        ("a.flag", Value::Bool(true)),
        ("a.word", Value::Text("x".to_owned())),
    ];
    let expected: Vec<_> = expected.map(|(k, v)| (k.to_owned(), v)).into();
    assert_eq!(found.values, expected);
    assert_eq!(found.problems, ["a.list: not a single value"]);
    assert!(parse_section("a", "count = ").is_err());
}

/// Each half of a key is checked, a whole number is held to a number's limits, and control
/// characters are escaped in the schema.
#[test]
fn edges() {
    for key in ["a.B", "A.b"] {
        assert!(
            Registry::new([definition(key, Kind::Bool, None)]).is_err(),
            "{key}"
        );
    }
    let settings = registry()
        .resolve(saved(&[("b.depth", Value::Integer(101))]), [])
        .unwrap();
    assert_eq!(
        settings.get("b.depth"),
        Some((&Value::Number(2.0), Layer::Default))
    );
    assert_eq!(settings.problems.len(), 1);
    let mut broken = definition("a.flag", Kind::Bool, None);
    broken.description = "two\nlines";
    let schema = Registry::new([broken]).unwrap().schema();
    assert!(schema.contains("two\\u000alines"), "{schema}");
}

#[test]
fn keys_take_digits_and_underscores() {
    for key in ["a.b_c", "a.b2", "n2k.on"] {
        assert!(
            Registry::new([definition(key, Kind::Bool, None)]).is_ok(),
            "{key}"
        );
    }
}

/// Signal K names: camelCase and more than two names, in tables of the section's file.
#[test]
fn deeper_keys() {
    let keys = [
        "design.aisShipType",
        "design.airHeight",
        "design.draft.maximum",
        "design.draft.schema",
    ];
    let registry = Registry::new(keys.map(|key| definition(key, COUNT, None))).unwrap();
    assert_eq!(registry.sections(), ["design"]);
    let found = parse_section(
        "design",
        "schema = 1\nairHeight = 2\n[draft]\nmaximum = 3\n\"a.b\" = 4\n",
    )
    .unwrap();
    assert_eq!(
        found.values,
        saved(&[
            ("design.airHeight", Value::Integer(2)),
            ("design.draft.maximum", Value::Integer(3)),
        ])
    );
    assert_eq!(found.problems.len(), 1);
}

/// A key cannot also be the beginning of another, in either order.
#[test]
fn a_key_is_not_a_table_too() {
    let short = definition("a.b", Kind::Bool, None);
    let long = definition("a.b.c", Kind::Bool, None);
    assert!(Registry::new([short, long]).is_err());
    assert!(Registry::new([long, short]).is_err());
    let beside = definition("a.bc", Kind::Bool, None);
    assert!(Registry::new([short, beside]).is_ok());
}

/// A file without the version, or with another, says so and is still read.
#[test]
fn the_version_of_a_file() {
    for text in ["x = 1\n", "schema = 2\nx = 1\n", "schema = \"1\"\nx = 1\n"] {
        let found = parse_section("a", text).unwrap();
        assert_eq!(found.values.len(), 1, "{text}");
        assert_eq!(found.problems.len(), 1, "{text}");
        assert!(found.problems[0].contains("schema"), "{text}");
    }
}
