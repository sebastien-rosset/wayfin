//! Tests for SPEC-0026 criteria 6 to 10 (the catalogue API and the consistency of its data).
//!
//! Written before the generator: they fail against the stubs by design. The values were read from
//! `third-party-data/canboat/canboat-9.2.0/canboat.json` by hand.

use std::time::Duration;

use super::*;
use crate::n2k::fast::{FastPacketAssembler, Limits, Reassembled};
use crate::n2k::{CanId, Frame};

fn one(pgn: u32) -> PgnInfo {
    let rows = lookup(pgn);
    assert_eq!(rows.len(), 1, "{pgn}");
    rows[0]
}

// --- criterion 6 --------------------------------------------------------------------------------

#[test]
fn the_version_is_the_pinned_one() {
    assert_eq!(DATABASE_VERSION, "10.2.0");
}

#[test]
fn the_table_has_the_rows_of_the_database() {
    // 654 definitions in the file, 8 of them fallbacks for ranges: 646 rows for 346 numbers, and 39
    // of J1939 (SPEC-0176), and 5 of the supplement (SPEC-0178).
    assert_eq!(entries().len(), 691);
    let mut numbers: Vec<u32> = entries().iter().map(|e| e.pgn).collect();
    numbers.dedup();
    assert_eq!(numbers.len(), 386);
}

#[test]
fn the_rows_are_sorted_by_pgn() {
    assert!(entries().windows(2).all(|pair| pair[0].pgn <= pair[1].pgn));
}

#[test]
fn lookup_gives_the_rows_of_a_number_and_nothing_for_another() {
    assert_eq!(lookup(126_208).len(), 7);
    assert_eq!(lookup(126_720).len(), 70);
    assert_eq!(lookup(130_816).len(), 24);
    assert_eq!(lookup(60_416).len(), 5);
    assert!(lookup(126_208).iter().all(|e| e.pgn == 126_208));
    for none in [0, 59_393, 127_000, 131_072, u32::MAX] {
        assert!(lookup(none).is_empty(), "{none}");
    }
}

// --- criterion 7 --------------------------------------------------------------------------------

#[test]
fn position_rapid_update() {
    let e = one(129_025);
    assert_eq!(e.id, "positionRapidUpdate");
    assert_eq!(e.description, "Position, Rapid Update");
    assert_eq!(e.transmission, Transmission::Single);
    assert_eq!(
        (e.priority, e.length, e.min_length, e.complete),
        (Some(2), Some(8), None, true)
    );
}

#[test]
fn gnss_position_data_is_a_fast_packet_of_varying_length() {
    let e = one(129_029);
    assert_eq!(e.id, "gnssPositionData");
    assert_eq!(e.transmission, Transmission::Fast);
    assert_eq!(
        (e.priority, e.length, e.min_length),
        (Some(3), None, Some(43))
    );
}

#[test]
fn the_iso_pgns() {
    let request = one(59_904);
    assert_eq!(request.id, "isoRequest");
    assert_eq!(
        (request.transmission, request.priority, request.length),
        (Transmission::Single, Some(6), Some(3))
    );
    let claim = one(60_928);
    assert_eq!(claim.id, "isoAddressClaim");
    assert_eq!(claim.length, Some(8));
    let commanded = one(65_240);
    assert_eq!(commanded.id, "isoCommandedAddress");
    assert_eq!(commanded.transmission, Transmission::Iso);
    assert!(!commanded.complete);
}

#[test]
fn single_frame_navigation_pgns() {
    for (pgn, id) in [(127_250, "vesselHeading"), (130_306, "windData")] {
        let e = one(pgn);
        assert_eq!(e.id, id);
        assert_eq!(e.transmission, Transmission::Single);
        assert_eq!((e.priority, e.length), (Some(2), Some(8)));
    }
}

#[test]
fn a_definition_without_a_priority_has_none() {
    assert!(lookup(126_720).iter().any(|e| e.priority.is_none()));
    assert!(lookup(126_720).iter().any(|e| e.priority.is_some()));
}

#[test]
fn the_group_functions_of_126208_are_fast() {
    let ids: Vec<&str> = lookup(126_208).iter().map(|e| e.id).collect();
    assert_eq!(ids[0], "nmeaRequestGroupFunction");
    assert!(ids.contains(&"nmeaCommandGroupFunction"));
    assert!(
        lookup(126_208)
            .iter()
            .all(|e| e.transmission == Transmission::Fast)
    );
}

// --- criteria 8 and 9 ---------------------------------------------------------------------------

#[test]
fn a_number_with_rows_is_sent_as_its_rows_say() {
    assert_eq!(transmission(129_025), Some(Transmission::Single));
    assert_eq!(transmission(129_029), Some(Transmission::Fast));
    assert_eq!(transmission(65_240), Some(Transmission::Iso));
    assert_eq!(transmission(126_208), Some(Transmission::Fast));
    assert_eq!(transmission(61_184), Some(Transmission::Single));
}

#[test]
fn a_number_without_rows_is_sent_as_its_range_says() {
    // 0xE800 to 0xFFFF: single frame.
    for single in [59_393, 60_000, 65_279, 65_535] {
        assert_eq!(transmission(single), Some(Transmission::Single), "{single}");
    }
    // 126208 to 126975 and 130816 to 131071: fast packet.
    for fast in [126_463, 126_900, 126_975, 130_900, 131_071] {
        assert_eq!(transmission(fast), Some(Transmission::Fast), "{fast}");
    }
}

#[test]
fn a_number_in_neither_is_unknown() {
    // The edges of the ranges, one step outside.
    for unknown in [
        0, 59_391, 65_536, 126_207, 126_976, 127_000, 130_815, 131_072,
    ] {
        assert_eq!(transmission(unknown), None, "{unknown}");
    }
    assert_eq!(transmission(u32::MAX), None);
}

#[test]
fn the_edges_of_the_ranges_belong_to_them() {
    assert_eq!(transmission(59_392), Some(Transmission::Single));
    assert_eq!(transmission(126_208), Some(Transmission::Fast));
    assert_eq!(transmission(130_816), Some(Transmission::Fast));
}

#[test]
fn is_fast_is_true_for_fast_packets_only() {
    for (pgn, expected) in [
        (129_029, true),
        (126_208, true),
        (126_900, true),
        (130_900, true),
        (129_025, false),
        (65_240, false),
        (60_000, false),
        (127_000, false),
        (0, false),
        (u32::MAX, false),
    ] {
        assert_eq!(is_fast(pgn), expected, "{pgn}");
    }
}

#[test]
fn is_fast_agrees_with_transmission_for_every_row() {
    for e in entries() {
        assert_eq!(
            is_fast(e.pgn),
            transmission(e.pgn) == Some(Transmission::Fast)
        );
        assert_eq!(is_fast(e.pgn), e.transmission == Transmission::Fast);
    }
}

#[test]
fn the_assembler_takes_it_and_joins_a_gnss_message() {
    let mut assembler = FastPacketAssembler::new(Limits::default(), is_fast);
    // PGN 129029, priority 3, source 0x23: identifier 0DF80523 (SPEC-0025).
    let id = CanId::new(0x0DF8_0523).expect("an identifier");
    let first = Frame::new(id, &[0x40, 10, 1, 2, 3, 4, 5, 6]).expect("a frame");
    let second = Frame::new(id, &[0x41, 7, 8, 9, 10, 0xFF, 0xFF, 0xFF]).expect("a frame");
    assert_eq!(assembler.push(Duration::ZERO, first), Reassembled::Pending);
    match assembler.push(Duration::from_millis(5), second) {
        Reassembled::Message(m) => assert_eq!(m.data, (1..=10).collect::<Vec<u8>>()),
        other => panic!("{other:?}"),
    }
}

// --- criterion 10: the data is consistent -------------------------------------------------------

#[test]
fn every_pgn_fits_in_18_bits_and_addressed_ones_have_a_zero_low_byte() {
    for e in entries() {
        assert!(e.pgn <= 0x3FFFF, "{}", e.pgn);
        if (e.pgn >> 8 & 0xFF) < 240 {
            assert_eq!(e.pgn & 0xFF, 0, "{} {}", e.pgn, e.id);
        }
    }
}

#[test]
fn fast_packets_are_in_the_high_numbers() {
    for e in entries() {
        if e.transmission == Transmission::Fast {
            assert!(e.pgn >= 126_208, "{} {}", e.pgn, e.id);
        }
    }
}

#[test]
fn no_row_is_empty_or_a_range() {
    for e in entries() {
        assert!(!e.id.is_empty() && !e.description.is_empty(), "{}", e.pgn);
        assert!(!e.id.starts_with("0x"), "{}: a range, not a PGN", e.id);
    }
}

#[test]
fn a_fixed_length_is_not_zero_and_only_one_definition_may_be_empty() {
    // 126998, configuration information, is three strings that may all be empty: its least length is 0.
    for e in entries() {
        assert_ne!(e.length, Some(0), "{}", e.id);
        if e.min_length == Some(0) {
            assert_eq!(e.id, "configurationInformation");
        }
    }
}

#[test]
fn the_rows_of_one_number_agree_on_how_it_is_sent() {
    for pair in entries().windows(2) {
        if pair[0].pgn == pair[1].pgn {
            assert_eq!(
                pair[0].transmission, pair[1].transmission,
                "{}",
                pair[0].pgn
            );
        }
    }
}

#[test]
fn lookup_finds_the_first_and_the_last_row() {
    let all = entries();
    assert_eq!(lookup(all[0].pgn)[0], all[0]);
    let last = all[all.len() - 1];
    assert_eq!(lookup(last.pgn).last(), Some(&last));
}
