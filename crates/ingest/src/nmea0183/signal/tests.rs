//! Tests of SPEC-0032 criteria 1 to 6 and 9.

use proptest::prelude::*;

use super::*;

fn talker(text: &str) -> Talker {
    Talker::new(text).expect("a talker")
}

fn signal_of(talker_text: &str, id: &str) -> Option<Signal> {
    signal(talker(talker_text), id)
}

const SYSTEMS: [(Constellation, &str); 6] = [
    (Constellation::Gps, "GP"),
    (Constellation::Glonass, "GL"),
    (Constellation::Galileo, "GA"),
    (Constellation::Beidou, "GB"),
    (Constellation::Qzss, "GQ"),
    (Constellation::Navic, "GI"),
];

fn talker_of(constellation: Constellation) -> &'static str {
    SYSTEMS
        .iter()
        .find(|(c, _)| *c == constellation)
        .map(|(_, t)| *t)
        .expect("every system has a talker")
}

// Criterion 1.
#[test]
fn the_table_is_well_formed() {
    assert_eq!(SIGNALS.len(), 52);
    for (i, row) in SIGNALS.iter().enumerate() {
        assert!(row.id <= 12, "{row:?}");
        assert!(!row.name.is_empty(), "{row:?}");
        for other in &SIGNALS[i + 1..] {
            assert!(
                !(row.constellation == other.constellation && row.id == other.id),
                "{row:?} twice"
            );
        }
    }
    for (constellation, _) in SYSTEMS {
        let all = SIGNALS
            .iter()
            .find(|r| r.constellation == constellation && r.id == 0)
            .expect("every system has id 0");
        assert_eq!(all.name, "all signals");
    }
    let confirmed: Vec<(Constellation, u8)> = SIGNALS
        .iter()
        .filter(|r| r.confirmed)
        .map(|r| (r.constellation, r.id))
        .collect();
    let expected = [
        (Constellation::Gps, 1),
        (Constellation::Gps, 6),
        (Constellation::Glonass, 1),
        (Constellation::Glonass, 3),
        (Constellation::Galileo, 2),
        (Constellation::Galileo, 7),
        (Constellation::Beidou, 1),
        (Constellation::Beidou, 11),
    ];
    assert_eq!(confirmed.len(), expected.len());
    for item in expected {
        assert!(confirmed.contains(&item), "{item:?} is not confirmed");
    }
}

// Criterion 2.
#[test]
fn every_row_is_found_by_its_talker_and_id() {
    for row in SIGNALS {
        let id = format!("{:X}", row.id);
        let found = signal_of(talker_of(row.constellation), &id);
        assert_eq!(
            found,
            Some(Signal {
                constellation: row.constellation,
                id: row.id,
                name: Some(row.name),
            }),
            "{row:?}"
        );
    }
}

// Criterion 2, a few names written out so that the table itself is checked, not only read back.
#[test]
fn some_names_as_the_manuals_give_them() {
    let name = |t: &str, id: &str| signal_of(t, id).and_then(|s| s.name);
    assert_eq!(name("GP", "1"), Some("L1 C/A"));
    assert_eq!(name("GP", "6"), Some("L2C-L"));
    assert_eq!(name("GA", "7"), Some("L1-BC"));
    assert_eq!(name("GA", "2"), Some("E5b"));
    assert_eq!(name("GB", "B"), Some("B2I"));
    assert_eq!(name("GL", "3"), Some("L2 C/A"));
    assert_eq!(name("GQ", "A"), Some("L6E"));
    assert_eq!(name("GI", "5"), Some("L1-SPS"));
    assert_eq!(name("GP", "0"), Some("all signals"));
}

// Criterion 3.
#[test]
fn the_talker_gives_the_system() {
    for (constellation, text) in SYSTEMS {
        assert_eq!(
            Constellation::from_talker(talker(text)),
            Some(constellation)
        );
    }
    assert_eq!(
        Constellation::from_talker(talker("BD")),
        Some(Constellation::Beidou)
    );
    for text in ["GN", "HE", "II", "SD", "00", "gp"] {
        let Some(t) = Talker::new(text) else { continue };
        assert_eq!(Constellation::from_talker(t), None, "{text}");
        assert_eq!(signal(t, "1"), None, "{text}");
    }
    assert_eq!(
        signal_of("BD", "1").map(|s| s.constellation),
        Some(Constellation::Beidou)
    );
}

// Criterion 4.
#[test]
fn an_id_that_is_not_one_hex_digit_is_no_signal() {
    for bad in ["", "a", "10", "G", "-1", " 1", "1 ", "\u{661}", "٣", "ＡＢ"] {
        assert_eq!(signal_of("GP", bad), None, "{bad:?}");
    }
}

// Criterion 5.
#[test]
fn a_reserved_id_has_no_name() {
    assert_eq!(
        signal_of("GP", "9"),
        Some(Signal {
            constellation: Constellation::Gps,
            id: 9,
            name: None
        })
    );
    assert_eq!(
        signal_of("GA", "F"),
        Some(Signal {
            constellation: Constellation::Galileo,
            id: 15,
            name: None
        })
    );
    assert_eq!(signal_of("GI", "6").map(|s| s.name), Some(None));
}

// Criterion 6.
#[test]
fn one_number_is_another_signal_on_another_system() {
    let names: Vec<Option<&str>> = ["GP", "GL", "GA", "GB", "GQ", "GI"]
        .iter()
        .map(|t| signal_of(t, "1").and_then(|s| s.name))
        .collect();
    assert_eq!(
        names,
        [
            Some("L1 C/A"),
            Some("L1 C/A"),
            Some("E5a"),
            Some("B1I"),
            Some("L1 C/A"),
            Some("L5-SPS")
        ]
    );
    let systems: Vec<Constellation> = ["GP", "GL", "GA", "GB", "GQ", "GI"]
        .iter()
        .filter_map(|t| signal_of(t, "1").map(|s| s.constellation))
        .collect();
    assert_eq!(systems.len(), 6);
    assert_eq!(systems[2], Constellation::Galileo);
}

proptest! {
    // Criterion 9.
    #[test]
    fn signal_never_panics(first in 0u8..=255, second in 0u8..=255, id in ".{0,6}") {
        if let Ok(text) = std::str::from_utf8(&[first, second]) {
            if let Some(t) = Talker::new(text) {
                let _ = signal(t, &id);
                let _ = Constellation::from_talker(t);
            }
        }
    }
}
