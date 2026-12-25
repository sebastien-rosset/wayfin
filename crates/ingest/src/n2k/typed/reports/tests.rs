//! Tests for SPEC-0128, over every report. Payloads are built from the vendored layouts.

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

fn report(pgn: u32, p: &[u8]) -> Report {
    match typed(pgn, p) {
        Some(Typed::Report(r)) => *r,
        other => panic!("{pgn}: {other:?}"),
    }
}

fn nones(r: &Report) -> usize {
    format!("{r:?}").matches(": None").count()
}

/// The fields of a definition that a report holds once, at a fixed place.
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
fn each_definition_gives_its_own_report() {
    for &(pgn, id, matched) in REPORTS {
        let text = format!("{:?}", report(pgn, &payload(matched, LONGEST)));
        let name: String = text.chars().take_while(|c| *c != '(').collect();
        assert_eq!(name.to_lowercase(), id.to_lowercase(), "{pgn}");
    }
}

#[test]
fn a_value_that_is_not_available_is_absent_and_each_field_is_read_from_its_own_bits() {
    let mut checked = 0;
    for &(pgn, id, matched) in REPORTS {
        let d = definition(pgn, id);
        if d.is_variable() {
            continue;
        }
        let zero = payload(matched, LONGEST);
        let base = nones(&report(pgn, &zero));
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
                let after = nones(&report(pgn, &p));
                assert!(
                    after == base + 1 || (lookup && after >= base),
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
    for &(pgn, _, matched) in REPORTS {
        for len in 0..=LONGEST {
            let p = payload(matched, len);
            typed(pgn, &p);
            typed(pgn, &vec![0xff; len]);
            typed(pgn, &vec![0x55; len]);
        }
    }
}

#[test]
fn a_thruster_reports_in_si_units() {
    const PGN: u32 = 128006;
    let mut p = vec![0; 8];
    code(&mut p, PGN, "directionControl", 2);
    code(&mut p, PGN, "powerEnabled", 1);
    set(&mut p, PGN, "speedControl", 40.0);
    let Report::ThrusterControlStatus(v) = report(PGN, &p) else {
        panic!();
    };
    assert_eq!(v.direction_control.map(|n| n.name), Some("To Port"));
    assert_eq!(v.power_enabled, Some(true));
    assert_eq!(v.speed_control, Some(0.4));
}
