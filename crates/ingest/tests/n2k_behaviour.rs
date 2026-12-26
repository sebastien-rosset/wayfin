//! SPEC-0137: what the decoders that have rules of their own give, held still while PGN processing is
//! unified. Each number's results over a fixed set of payloads are hashed into `n2k_behaviour.txt`.
//!
//! A change of hash is a change of behaviour: say which rule changed and why, then write the file again
//! with `N2K_BEHAVIOUR=write cargo test -p ingest --test n2k_behaviour`.

use std::fmt::Write as _;

use ingest::n2k::pgn::definitions;
use ingest::n2k::typed::{ais_transmitted, typed};

#[path = "n2k_payloads/mod.rs"]
mod n2k_payloads;
use n2k_payloads::{NUMBERS, Random, hash, payloads};

fn behaviour(pgn: u32) -> u64 {
    let mut digest = 0xcbf2_9ce4_8422_2325;
    let mut random = Random(u64::from(pgn) * 0x9e37_79b9 + 1);
    let mut text = String::new();
    let mut read = |p: &[u8]| {
        text.clear();
        let _ = write!(text, "{:?}{}", typed(pgn, p), ais_transmitted(pgn, p));
        hash(&mut digest, &text);
    };
    let known = definitions(pgn);
    if known.is_empty() {
        payloads(None, &mut random, &mut read);
    }
    for definition in known {
        payloads(Some(definition), &mut random, &mut read);
    }
    digest
}

#[test]
fn the_rules_of_the_hand_written_decoders_are_unchanged() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/n2k_behaviour.txt");
    let now: String = NUMBERS
        .iter()
        .map(|&pgn| format!("{pgn} {:016x}\n", behaviour(pgn)))
        .collect();
    if std::env::var("N2K_BEHAVIOUR").is_ok_and(|v| v == "write") {
        std::fs::write(path, &now).unwrap();
    }
    let held = std::fs::read_to_string(path).unwrap_or_default();
    let held: Vec<&str> = held.lines().collect();
    let changed: Vec<&str> = now.lines().filter(|l| !held.contains(l)).collect();
    assert!(changed.is_empty(), "behaviour changed for: {changed:#?}");
    assert_eq!(held.len(), NUMBERS.len());
}
