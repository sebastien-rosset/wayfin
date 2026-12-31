//! SPEC-0250: the reference of every setting and document field.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use engine_api::{Literal, ReferenceRead, Safer, SettingKind};

const KINDS: [&str; 7] = [
    "settings",
    "routing-profile",
    "connection",
    "action",
    "anchor",
    "limit",
    "recording",
];

// Criteria 1, 2 and 5: every declaration, read with no data directory.
#[test]
fn every_kind_is_listed_and_every_entry_is_whole() {
    let reference = engine::reference();
    assert_eq!(reference.kinds(), KINDS);
    for kind in KINDS {
        let entries = reference.entries(kind).expect("a kind");
        assert!(!entries.is_empty(), "{kind}");
        assert_eq!(config::reference::check(&entries), Vec::<String>::new());
    }
    assert!(reference.entries("nothing").is_none());
}

// Criterion 4.
#[test]
fn the_tables_of_a_routing_profile_give_what_standard_has_there() {
    let entries = engine::reference()
        .entries("routing-profile")
        .expect("kind");
    let default = |name: &str| {
        let entry = entries.iter().find(|e| e.name == name);
        entry.unwrap_or_else(|| panic!("{name}")).default
    };
    let number = |value| Some(Literal::Number(value));
    assert_eq!(default("land"), number(50.0));
    assert_eq!(default("night.land"), number(50.0));
    assert_eq!(default("night.unlit_marks"), number(50.0));
    assert_eq!(default("minimum.land"), number(25.0));
    assert_eq!(default("close_quarters.land"), number(0.5));
    assert_eq!(default("close_quarters.length"), number(2000.0));
    assert_eq!(default("cable_margin"), None);
    let land = entries.iter().find(|e| e.name == "land").expect("land");
    assert_eq!(land.safer, Safer::Larger);
    assert!(matches!(land.value, SettingKind::Number { unit: "m", min, .. } if min == 1.0));
}
