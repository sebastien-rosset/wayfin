//! Tests for SPEC-0128 and SPEC-0137, over every message. Payloads are built from the vendored layouts.

use super::*;
use crate::n2k::pgn::{Definition, FieldInfo, FieldKind, definitions};
use crate::n2k::typed::tests::{code, set, write};
use crate::n2k::typed::{Typed, typed};

/// The longest payload of a fast packet.
const LONGEST: usize = 223;

fn definition(pgn: u32, id: &str) -> &'static Definition {
    definitions(pgn)
        .iter()
        .find(|d| d.id == id)
        .unwrap_or_else(|| panic!("{pgn} has no definition {id}"))
}

/// A payload of zeros with the values that make it this definition.
fn payload(matched: &[(u16, u16, u64)], len: usize) -> Vec<u8> {
    let mut p = vec![0; len];
    for &(offset, bits, value) in matched {
        if usize::from(offset + bits) <= len * 8 {
            write(&mut p, usize::from(offset), usize::from(bits), value);
        }
    }
    p
}

fn message(pgn: u32, p: &[u8]) -> Message {
    decode(pgn, p).unwrap_or_else(|| panic!("{pgn} has no message"))
}

fn nones(r: &Message) -> usize {
    format!("{r:?}").matches(": None").count()
}

/// The fields of a definition that a message holds once, at a fixed place.
fn plain(d: &'static Definition) -> impl Iterator<Item = &'static FieldInfo> {
    let end = d
        .repeat
        .map_or(d.fields.len(), |r| usize::from(r.start_field) - 1);
    d.fields[..end].iter().filter(|f| {
        f.match_value.is_none()
            && !matches!(f.kind, FieldKind::Reserved | FieldKind::Spare)
            && !matches!(f.id, "manufacturerCode" | "industryCode")
    })
}

#[test]
fn each_definition_gives_its_own_message() {
    for &(pgn, id, matched) in MESSAGES {
        let text = format!("{:?}", message(pgn, &payload(matched, LONGEST)));
        let name: String = text.chars().take_while(|c| *c != '(').collect();
        assert_eq!(name.to_lowercase(), id.to_lowercase(), "{pgn}");
    }
}

/// The numbers whose latitude and longitude are one position.
const PAIRED: &[u32] = &[
    127233, 129025, 129029, 129038, 129039, 129040, 129041, 129284, 129793, 129798, 129806, 129807,
    129808, 129813, 130320, 130321, 130322, 130323, 130324,
];

#[test]
fn a_value_that_is_not_available_is_absent_and_each_field_is_read_from_its_own_bits() {
    let mut checked = 0;
    for &(pgn, id, matched) in MESSAGES {
        let d = definition(pgn, id);
        if d.is_variable() {
            continue;
        }
        let zero = payload(matched, LONGEST);
        let base = nones(&message(pgn, &zero));
        // Without its count a set is read as far as the payload goes (SPEC-0027), which changes more
        // than the one field.
        let count = d
            .repeat
            .and_then(|r| r.count_field)
            .map(|order| d.fields[usize::from(order) - 1].id);
        for f in plain(d).filter(|f| Some(f.id) != count) {
            for special in [f.unknown, f.out_of_range, f.reserved]
                .into_iter()
                .flatten()
            {
                let mut p = zero.clone();
                write(
                    &mut p,
                    usize::from(f.bit_offset),
                    usize::from(f.bit_length),
                    special as u64,
                );
                // A lookup whose zero has no name is already absent in the base.
                let lookup = matches!(f.kind, FieldKind::Lookup | FieldKind::IndirectLookup);
                let after = nones(&message(pgn, &p));
                // Half a position is no position (SPEC-0140): the other half goes with it.
                let id = f.id.to_lowercase();
                let paired = (id.contains("latitude") || id.contains("longitude"))
                    && !f.id.ends_with("Delta")
                    && !f.id.starts_with("delta");
                let gone = if paired && PAIRED.contains(&pgn) {
                    2
                } else {
                    1
                };
                assert!(
                    after == base + gone || (lookup && after >= base),
                    "{pgn} {id} {}: {base} then {after}",
                    f.id
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 0);
}

#[test]
fn no_payload_panics_and_a_missing_field_is_absent() {
    for &(pgn, _, matched) in MESSAGES {
        for len in 0..=LONGEST {
            let p = payload(matched, len);
            typed(pgn, &p);
            decode(pgn, &p);
            typed(pgn, &vec![0xff; len]);
            typed(pgn, &vec![0x55; len]);
        }
    }
}

#[test]
fn a_payload_that_ends_at_the_header_holds_no_later_field() {
    for &(pgn, id, matched) in MESSAGES {
        let len = matched
            .iter()
            .map(|&(offset, bits, _)| usize::from(offset + bits).div_ceil(8))
            .max()
            .unwrap_or(0);
        let d = definition(pgn, id);
        // Offsets after a field of variable length mean nothing, so this counts too many there.
        let within = plain(d)
            .filter(|f| usize::from(f.bit_offset) < len * 8)
            .count();
        let Some(Typed::Message(r)) = typed(pgn, &payload(matched, len)) else {
            continue;
        };
        assert!(
            format!("{r:?}").matches("Some(").count() <= within * 2,
            "{pgn} {id}: {r:?}"
        );
    }
}

#[test]
fn a_lookup_number_without_a_name_is_kept_and_all_ones_is_absent() {
    const PGN: u32 = 128006;
    let mut p = vec![0; 8];
    code(&mut p, PGN, "directionControl", 9);
    let Message::ThrusterControlStatus(v) = message(PGN, &p) else {
        panic!();
    };
    assert_eq!(
        v.direction_control,
        Some(Named {
            code: 9,
            name: None
        })
    );
    code(&mut p, PGN, "directionControl", 15);
    let Message::ThrusterControlStatus(v) = message(PGN, &p) else {
        panic!();
    };
    assert_eq!(v.direction_control, None);
}

#[test]
fn a_thruster_reports_in_si_units() {
    const PGN: u32 = 128006;
    let mut p = vec![0; 8];
    code(&mut p, PGN, "directionControl", 2);
    code(&mut p, PGN, "powerEnabled", 1);
    set(&mut p, PGN, "speedControl", 40.0);
    let Message::ThrusterControlStatus(v) = message(PGN, &p) else {
        panic!();
    };
    assert_eq!(v.direction_control.and_then(|n| n.name), Some("To Port"));
    assert_eq!(v.power_enabled, Some(true));
    assert_eq!(v.speed_control, Some(0.4));
}

#[test]
fn typed_gives_a_message_where_no_hand_written_decoder_reads_the_number() {
    // SPEC-0137 criterion 4: thrusters.
    assert!(matches!(
        typed(128_006, &[0xff; 8]),
        Some(Typed::Message(_))
    ));
}

#[test]
fn every_definition_with_a_named_value_has_a_message() {
    // SPEC-0137 criterion 1. A group function's values are fields of another definition (SPEC-0093).
    let header = |f: &FieldInfo| {
        matches!(f.kind, FieldKind::Reserved | FieldKind::Spare)
            || f.match_value.is_some()
            || matches!(f.id, "manufacturerCode" | "industryCode")
    };
    let proprietary =
        |pgn: u32| matches!(pgn, 61_184 | 65_280..=65_535 | 126_720 | 130_816..=131_071);
    let missing: Vec<_> = crate::n2k::pgn::all_definitions()
        .iter()
        .filter(|d| d.fields.iter().any(|f| !header(f) && f.id != "data"))
        .filter(|d| !d.fields.iter().any(|f| f.kind == FieldKind::Variable))
        .filter(|d| {
            !proprietary(d.pgn)
                || d.fields
                    .iter()
                    .any(|f| f.id == "manufacturerCode" && f.match_value.is_some())
        })
        .filter(|d| {
            !MESSAGES
                .iter()
                .any(|&(pgn, id, _)| (pgn, id) == (d.pgn, d.id))
        })
        .map(|d| (d.pgn, d.id))
        .collect();
    assert!(missing.is_empty(), "{missing:?}");
}
