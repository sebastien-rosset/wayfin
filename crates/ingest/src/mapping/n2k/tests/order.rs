//! SPEC-0169: which source of a value is used.

use super::*;

const DEPTH: &str = "environment.depth.belowTransducer";
const DPT: &str = "SDDPT,4.0,0.5";
const DBT: &str = "SDDBT,13.1,f,4.0,M,2.2,F";

/// What a connection says: a sentence, or PGN 128267.
#[derive(Clone, Copy)]
enum Says {
    Sentence(&'static str),
    Pgn,
}

/// A store of connections with these priorities, a lower one being preferred.
fn boat(connections: &[(&str, u32)]) -> Store {
    let origins: Vec<Origin> = connections
        .iter()
        .map(|&(name, tier)| Origin::new(name).with_tier(tier))
        .collect();
    Store::new(store_config(&origins))
}

fn say(store: &mut Store, at: Monotonic, connection: &str, says: Says) {
    let origin = Origin::new(connection);
    match says {
        Says::Sentence(body) => {
            let line = format!("${body}*{:02X}", crate::nmea0183::checksum(body));
            for statement in crate::receive::receive(line.as_bytes(), &origin).unwrap() {
                store.apply_statement(at, statement);
            }
        }
        Says::Pgn => {
            let mut depth = Payload::new(128_267);
            depth.set("depth", 4.0);
            for e in entries(&depth.message(), &origin) {
                store.apply(at, &e.key, &e.source, e.report);
            }
        }
    }
}

fn selected(store: &mut Store, now: Monotonic) -> String {
    store.tick(now);
    let key = Key::own(DEPTH).unwrap();
    let snapshot = store.cell().load();
    let source = snapshot.selected(&key).expect("a depth");
    source.as_str().to_owned()
}

/// The protocol and connection of the source selected, when all speak at once.
fn winner(connections: &[(&str, u32)], said: &[(&str, Says)]) -> String {
    let mut store = boat(connections);
    for &(connection, says) in said {
        say(&mut store, Monotonic::ZERO, connection, says);
    }
    selected(&mut store, Monotonic::ZERO)
}

// Criterion 1.
#[test]
fn the_priority_of_the_connection_comes_first() {
    let connections = [("first", 1), ("second", 2)];
    for (said, expected) in [
        // A poorer sentence on the preferred connection, and the protocol that ties go to elsewhere.
        (
            [("first", Says::Sentence(DBT)), ("second", Says::Pgn)],
            "nmea0183:first:",
        ),
        (
            [("first", Says::Pgn), ("second", Says::Sentence(DPT))],
            "nmea2000:first:",
        ),
    ] {
        let source = winner(&connections, &said);
        assert!(source.starts_with(expected), "{source}");
    }
}

// Criterion 2.
#[test]
fn at_one_priority_the_rank_of_the_message_comes_before_the_protocol_and_the_id() {
    let said = [("a", Says::Sentence(DBT)), ("b", Says::Pgn)];
    assert!(winner(&[("a", 1), ("b", 1)], &said).starts_with("nmea2000:b:"));
    let said = [("a", Says::Sentence(DBT)), ("b", Says::Sentence(DPT))];
    assert_eq!(winner(&[("a", 1), ("b", 1)], &said), "nmea0183:b:SDDPT");
}

// Criterion 3.
#[test]
fn at_one_priority_and_rank_nmea2000_comes_before_nmea0183() {
    let connections = [("a", 1), ("b", 1)];
    for said in [
        [("a", Says::Sentence(DPT)), ("b", Says::Pgn)],
        [("b", Says::Sentence(DPT)), ("a", Says::Pgn)],
    ] {
        assert!(winner(&connections, &said).starts_with("nmea2000:"));
    }
}

// Criterion 4: the order given, which is that of the ids, comes last.
#[test]
fn what_is_equal_in_all_goes_by_the_order_given() {
    let said = [("b", Says::Pgn), ("a", Says::Pgn)];
    assert!(winner(&[("a", 1), ("b", 1)], &said).starts_with("nmea2000:a:"));
    assert!(winner(&[("b", 1), ("a", 1)], &said).starts_with("nmea2000:b:"));
}

// Criterion 6, with NMEA 2000 preferred.
#[test]
fn the_next_source_takes_over_from_a_silent_one_and_gives_way_again() {
    let mut store = boat(&[("can0", 1), ("old", 2)]);
    for millis in (0..=20_000_u64).step_by(100) {
        let now = Monotonic::from_millis(millis);
        if millis % 1000 == 0 {
            say(&mut store, now, "old", Says::Sentence(DPT));
            if millis <= 3000 || millis >= 12_000 {
                say(&mut store, now, "can0", Says::Pgn);
            }
        }
        let expected = if millis <= 8000 || millis >= 17_000 {
            "nmea2000:can0:"
        } else {
            "nmea0183:old:"
        };
        let source = selected(&mut store, now);
        assert!(source.starts_with(expected), "{source} at {millis} ms");
    }
}
