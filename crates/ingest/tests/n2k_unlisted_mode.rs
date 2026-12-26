//! SPEC-0138 R2 for NMEA 2000 (#500): a mode or method that is sent and not recognised is not live. One
//! that is not sent says nothing, as before.

#![allow(clippy::unwrap_used)]

use engine_api::Monotonic;
use ingest::mapping::Origin;
use ingest::mapping::n2k::Mapper;
use ingest::n2k::Message;
use ingest::n2k::pgn::definitions;
use navcore::store::Report;

#[path = "n2k_payloads/mod.rs"]
#[allow(dead_code)]
mod n2k_payloads;
use n2k_payloads::set;

/// A payload of `pgn` with the given raw values and every other bit zero.
fn message(pgn: u32, values: &[(&str, u64)]) -> Message {
    let mut data = vec![0; 43];
    for (id, value) in values {
        let field = definitions(pgn)[0]
            .fields
            .iter()
            .find(|f| f.id == *id)
            .unwrap();
        set(
            &mut data,
            field.bit_offset.into(),
            field.bit_length.into(),
            *value,
        );
    }
    Message {
        pgn,
        priority: 3,
        source: 1,
        destination: None,
        time: None,
        data,
    }
}

/// Unlisted numbers, and the two that mark a value as out of range.
const METHODS: [u64; 6] = [9, 10, 11, 12, 13, 14];
const MODES: [u64; 3] = [5, 13, 14];
/// "Not available".
const NONE: u64 = 15;

#[test]
fn a_cross_track_error_in_an_unrecognised_mode_is_not_valid() {
    let says = |mode| {
        let mut mapper = Mapper::new(Origin::new("can"));
        let sent = message(129283, &[("xteMode", mode), ("xte", 1000)]);
        mapper.course(&sent, Monotonic::ZERO).unwrap().1.says
    };
    for mode in MODES {
        assert!(says(mode).is_none(), "mode {mode}");
    }
    assert!(says(NONE).is_some());
}

/// What the store is told of the position of 129025 after a 129029 with `method`.
fn position_after(method: u64) -> (Vec<(String, bool)>, bool) {
    let mut mapper = Mapper::new(Origin::new("can"));
    let live = |report: &Report| matches!(report, Report::Value { .. });
    let fix = mapper
        .entries(&message(129029, &[("method", method)]), Monotonic::ZERO)
        .iter()
        .map(|e| (e.key.path.as_str().to_owned(), live(&e.report)))
        .collect();
    let rapid = mapper.entries(&message(129025, &[]), Monotonic::ZERO);
    (fix, rapid.iter().all(|e| live(&e.report)))
}

#[test]
fn an_unrecognised_method_voids_the_fix_and_the_positions_that_follow() {
    for method in METHODS {
        let (fix, rapid) = position_after(method);
        for path in ["navigation.position", "navigation.gnss.methodQuality"] {
            assert!(
                fix.contains(&(path.to_owned(), false)),
                "method {method} {path}: {fix:?}"
            );
        }
        assert!(!rapid, "method {method}");
    }
    assert!(position_after(NONE).1);
}
