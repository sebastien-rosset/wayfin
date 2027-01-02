//! SPEC-0138: what NMEA 2000 messages tell the store, held still. For each number the mapper is fed the
//! fixed payloads in order, with time passing, and everything it says is hashed into
//! `n2k_store_behaviour.txt`.
//!
//! A change of hash is a change of what reaches the store: say which rule changed and why, then write the
//! file again with `N2K_BEHAVIOUR=write cargo test -p ingest --test n2k_store_behaviour`.

use std::fmt::Write as _;

use engine_api::Monotonic;
use ingest::mapping::Origin;
use ingest::mapping::ais::{is_ais, said_n2k};
use ingest::mapping::n2k::{ADDRESS_CLAIM, Mapper, ROWS};
use ingest::n2k::Message;
use ingest::n2k::pgn::{definitions, entries};

#[path = "n2k_payloads/mod.rs"]
mod n2k_payloads;
use n2k_payloads::{NUMBERS, Random, hash, payloads, set};

const GNSS_POSITION: u32 = 129_029;

/// The J1939 numbers that fill paths (SPEC-0196), locked beside the others.
const J1939_STORED: [u32; 11] = [
    61_443, 61_444, 61_445, 65_253, 65_257, 65_262, 65_263, 65_266, 65_270, 65_271, 65_272,
];

fn locked() -> impl Iterator<Item = u32> {
    NUMBERS.iter().copied().chain(J1939_STORED)
}

fn message(pgn: u32, source: u8, data: &[u8]) -> Message {
    Message {
        priority: 3,
        pgn,
        source,
        destination: None,
        time: None,
        data: data.to_vec(),
    }
}

/// Everything the mapper says of one message.
fn say(text: &mut String, mapper: &mut Mapper, message: &Message, at: Monotonic) {
    text.clear();
    let _ = write!(text, "{:?}", mapper.claim(message));
    let _ = write!(text, "{:?}", mapper.entries(message, at));
    let _ = write!(text, "{:?}", mapper.course(message, at));
    let _ = write!(text, "{:?}", mapper.device_alert(message));
    let _ = write!(text, "{:?}", Mapper::man_overboard(message));
    let _ = write!(text, "{:?}", mapper.status(message));
    if is_ais(message.pgn) {
        let _ = write!(text, "{:?}", said_n2k(message));
    }
}

/// The mapper fed one number's payloads: two senders, half a second apart, with each sender's address
/// claims and GNSS fixes mixed in, since they change what later messages say.
fn behaviour(pgn: u32) -> u64 {
    let mut digest = 0xcbf2_9ce4_8422_2325;
    let mut random = Random(u64::from(pgn) * 0x9e37_79b9 + 1);
    let aside = [ADDRESS_CLAIM, GNSS_POSITION].map(|other| {
        let mut all = Vec::new();
        for definition in definitions(other) {
            payloads(Some(definition), &mut random, |p| {
                all.push((other, p.to_vec()))
            });
        }
        all
    });
    let mut mapper = Mapper::new(Origin::new("bus"));
    let mut text = String::new();
    let mut step = 0_u32;
    let mut feed = |p: &[u8]| {
        step += 1;
        let at = Monotonic::from_millis(u64::from(step) * 500);
        let source = if step.is_multiple_of(5) { 7 } else { 8 };
        if step.is_multiple_of(37) {
            // A claim and a fix by turns.
            let turn = step as usize / 37;
            let list = &aside[turn % 2];
            let (other, data) = &list[turn / 2 % list.len()];
            say(&mut text, &mut mapper, &message(*other, source, data), at);
            hash(&mut digest, &text);
        }
        say(&mut text, &mut mapper, &message(pgn, source, p), at);
        hash(&mut digest, &text);
    };
    for definition in definitions(pgn) {
        payloads(Some(definition), &mut random, &mut feed);
    }
    digest
}

#[test]
fn what_reaches_the_store_is_unchanged() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/n2k_store_behaviour.txt");
    let now: String = locked()
        .map(|pgn| format!("{pgn} {:016x}\n", behaviour(pgn)))
        .collect();
    if std::env::var("N2K_BEHAVIOUR").is_ok_and(|v| v == "write") {
        let _ = std::fs::write(path, &now);
    }
    let held = std::fs::read_to_string(path).unwrap_or_default();
    let held: Vec<&str> = held.lines().collect();
    let changed: Vec<&str> = now.lines().filter(|l| !held.contains(l)).collect();
    assert!(changed.is_empty(), "behaviour changed for: {changed:#?}");
    assert_eq!(held.len(), locked().count());
}

/// Only the numbers with a hand-written decoder say anything. One of the others that starts to is a new
/// way into the store, which needs its rows in the lock above.
#[test]
fn a_number_without_a_hand_written_decoder_tells_the_store_nothing() {
    let mut mapper = Mapper::new(Origin::new("bus"));
    let mut text = String::new();
    say(&mut text, &mut mapper, &message(0, 8, &[]), Monotonic::ZERO);
    let nothing = text.clone();
    for entry in entries()
        .iter()
        .filter(|e| !locked().any(|pgn| pgn == e.pgn))
    {
        for definition in definitions(entry.pgn) {
            let mut base = [0x11_u8; 64];
            for f in definition.fields {
                for i in 0..usize::from(f.bit_length).min(64) {
                    let at = usize::from(f.bit_offset) + i;
                    if let (Some(value), Some(byte)) = (f.match_value, base.get_mut(at / 8)) {
                        let mask = 1 << (at % 8);
                        *byte = if value >> i & 1 == 1 {
                            *byte | mask
                        } else {
                            *byte & !mask
                        };
                    }
                }
            }
            for payload in [&base[..], &base[..8], &[0; 8], &[0xff; 8]] {
                say(
                    &mut text,
                    &mut mapper,
                    &message(entry.pgn, 8, payload),
                    Monotonic::ZERO,
                );
                assert_eq!(text, nothing, "{}", entry.pgn);
            }
        }
    }
}

/// The paths, timeouts and ranks of the table, which say when a value stops being live and whose wins.
#[test]
fn the_table_of_paths_is_unchanged() {
    let mut digest = 0xcbf2_9ce4_8422_2325;
    for row in ROWS {
        hash(
            &mut digest,
            &format!("{} {} {:?} {};", row.pgn, row.path, row.timeout, row.rank),
        );
    }
    assert_eq!(
        format!("{digest:016x}"),
        "4921289036085eda",
        "{} rows",
        ROWS.len()
    );
}

/// A position message has no quality of its own: the device's not-live fix speaks for it for 10 s.
#[test]
fn a_fix_that_is_not_live_voids_the_devices_positions_for_ten_seconds() {
    let field = |pgn: u32, id: &str| {
        let found = definitions(pgn)
            .iter()
            .flat_map(|d| d.fields)
            .find(|f| f.id == id);
        assert!(found.is_some(), "{pgn} {id}");
        found.map_or((0, 0), |f| {
            (usize::from(f.bit_offset), usize::from(f.bit_length))
        })
    };
    let mut fix = [0_u8; 43];
    let (offset, bits) = field(GNSS_POSITION, "method");
    // 6 is "estimated".
    set(&mut fix, offset, bits, 6);
    let mut rapid = [0_u8; 8];
    let (offset, bits) = field(129_025, "latitude");
    set(&mut rapid, offset, bits, 100_000);
    let mut over_ground = [0_u8; 8];
    let (offset, bits) = field(129_026, "sog");
    set(&mut over_ground, offset, bits, 500);
    let mut mapper = Mapper::new(Origin::new("bus"));
    let _ = mapper.entries(&message(GNSS_POSITION, 8, &fix), Monotonic::ZERO);
    let mut said = |pgn, payload: &[u8], secs| {
        let entries = mapper.entries(&message(pgn, 8, payload), Monotonic::from_secs(secs));
        format!("{:?}", entries.first().map(|e| &e.report))
    };
    for (pgn, payload) in [(129_025, &rapid), (129_026, &over_ground)] {
        assert_eq!(said(pgn, payload, 10), "Some(NoValidData)", "{pgn}");
        assert!(said(pgn, payload, 11).starts_with("Some(Value"), "{pgn}");
    }
}
