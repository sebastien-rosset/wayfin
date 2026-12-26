//! SPEC-0140, criterion 2: for every quantity a hand-written decoder keeps or drops, the declared rules
//! keep or refuse the same raw values. Each difference is listed with its reason.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::f64::consts::PI;

use ingest::n2k::pgn::{Definition, FieldInfo, FieldKind, Value, decode, definitions, to_si};
use ingest::n2k::rules;
use ingest::n2k::typed::typed;

#[path = "n2k_payloads/mod.rs"]
#[allow(dead_code)]
mod n2k_payloads;
use n2k_payloads::{NUMBERS, edges, set};

/// Where the rules and a hand-written decoder differ on purpose: (PGN, field, reason).
const DIFFERENT: &[(u32, &str, &str)] = &[
    (
        129029,
        "referenceStations",
        "a count of repetitions: the decoder lists the stations the payload holds",
    ),
    (
        129795,
        "numberOfBitsInBinaryDataField",
        "a length past the payload is judged where the data is cut out, not on the field",
    ),
    (
        129797,
        "numberOfBitsInBinaryDataField",
        "a length past the payload is judged where the data is cut out, not on the field",
    ),
];

/// Whether the field is a quantity at a fixed place: after a string the table does not say where a field
/// is, so the test cannot set it. `n2k::rules::tests` covers the rules of those.
fn settable(definition: &Definition, f: &FieldInfo) -> bool {
    quantity(f) && (f.bit_offset > 0 || core::ptr::eq(f, &definition.fields[0]))
}

/// What stands for "not available" where the database names no such value of a wide field: the largest
/// signed number (129029 latitude, longitude and altitude). A narrow field without one sends every value.
fn largest(f: &FieldInfo) -> Option<i64> {
    (f.signed && f.bit_length == 64).then_some(i64::MAX)
}

fn quantity(f: &FieldInfo) -> bool {
    matches!(
        f.kind,
        FieldKind::Number | FieldKind::Duration | FieldKind::Time | FieldKind::Date
    ) && f.match_value.is_none()
}

/// The raw values beside each limit a rule may have, where the edges of the width do not reach.
fn beside_limits(f: &FieldInfo) -> Vec<u64> {
    let step = f.resolution * to_si(f.unit).map_or(1.0, |(factor, _)| factor);
    let offset = f.offset * to_si(f.unit).map_or(1.0, |(factor, _)| factor);
    let mut limits = vec![
        0.0, 1.0, -1.0, 16.0, 251.0, 86_400.0, 86_401.0, 100_000.0, -100_000.0,
    ];
    limits.extend([PI / 2.0, -PI / 2.0, PI, -PI, 2.0 * PI]);
    if let Some((low, high)) = f.range {
        let factor = to_si(f.unit).map_or(1.0, |(factor, _)| factor);
        limits.extend([low * factor, high * factor]);
    }
    let width = u32::from(f.bit_length).min(64);
    let mask = u64::MAX >> (64 - width.max(1));
    limits
        .into_iter()
        .filter(|limit| limit.is_finite())
        .flat_map(|limit| {
            let at = ((limit - offset) / step).round() as i64;
            (-2..=2).map(move |near| at.saturating_add(near))
        })
        .filter(|raw| f.signed || *raw >= 0)
        .map(|raw| raw as u64 & mask)
        .collect()
}

/// Whether the hand-written decoder gives the same for `raw` as for "not available", and whether the
/// rules refuse it. `None` when the payload does not give the field a quantity.
fn judged(
    pgn: u32,
    definition: &Definition,
    f: &FieldInfo,
    base: &[u8],
    unknown: u64,
    raw: u64,
) -> Option<(bool, bool)> {
    let offset = usize::from(f.bit_offset);
    let length = usize::from(f.bit_length);
    let mut with = base.to_vec();
    set(&mut with, offset, length, raw);
    let mut without = base.to_vec();
    set(&mut without, offset, length, unknown);
    let mut decoded = decode(pgn, &with)?;
    if !core::ptr::eq(decoded.definition, definition) {
        return None;
    }
    let at = decoded
        .fields
        .iter()
        .position(|d| core::ptr::eq(d.info, f))?;
    if !matches!(decoded.fields[at].value, Value::Number(_)) {
        return None;
    }
    rules::apply(&mut decoded);
    let refused = matches!(decoded.fields[at].value, Value::Refused(_));
    let dropped = format!("{:?}", typed(pgn, &with)) == format!("{:?}", typed(pgn, &without));
    Some((dropped, refused))
}

#[test]
fn the_rules_refuse_what_the_hand_written_decoders_drop() {
    // By PGN and field: the raw values that differ, and whether the decoder dropped each.
    let mut differences: BTreeMap<(u32, &str), Vec<(u64, bool)>> = BTreeMap::new();
    for &pgn in NUMBERS {
        for definition in definitions(pgn) {
            for f in definition.fields.iter().filter(|f| settable(definition, f)) {
                let Some(unknown) = f.unknown.or_else(|| largest(f)) else {
                    continue;
                };
                for fill in [0x00, 0x11] {
                    let mut base = vec![fill; 223];
                    for m in definition.fields {
                        if let Some(value) = m.match_value {
                            set(
                                &mut base,
                                m.bit_offset.into(),
                                m.bit_length.into(),
                                value as u64,
                            );
                        }
                    }
                    let judged: Vec<(u64, bool, bool)> = edges(f.bit_length.into())
                        .into_iter()
                        .chain(beside_limits(f))
                        .filter_map(|raw| {
                            judged(pgn, definition, f, &base, unknown as u64, raw)
                                .map(|(dropped, refused)| (raw, dropped, refused))
                        })
                        .collect();
                    // A decoder that drops every value does not read the field.
                    if judged.iter().all(|(_, dropped, _)| *dropped) {
                        continue;
                    }
                    for (raw, dropped, refused) in judged {
                        if dropped != refused {
                            differences
                                .entry((pgn, f.id))
                                .or_default()
                                .push((raw, dropped));
                        }
                    }
                }
            }
        }
    }
    let unexplained: Vec<String> = differences
        .iter()
        .filter(|((pgn, field), _)| !DIFFERENT.iter().any(|d| d.0 == *pgn && d.1 == *field))
        .map(|((pgn, field), raws)| {
            format!("{pgn} {field}: {} values, first {:?}", raws.len(), raws[0])
        })
        .collect();
    assert!(unexplained.is_empty(), "{unexplained:#?}");
    for (pgn, field, _) in DIFFERENT {
        assert!(
            differences.contains_key(&(*pgn, *field)),
            "{pgn} {field} no longer differs: take it off the list"
        );
    }
}

/// Criterion 3: under every value of a reference, the rules void what the decoder voids.
#[test]
fn the_rules_void_what_a_reference_voids() {
    let mut unexplained = Vec::new();
    for &pgn in NUMBERS {
        for definition in definitions(pgn) {
            let references = definition
                .fields
                .iter()
                .filter(|f| f.id.to_lowercase().ends_with("reference"));
            for reference in references {
                for f in definition.fields.iter().filter(|f| settable(definition, f)) {
                    let Some(unknown) = f.unknown.or_else(|| largest(f)) else {
                        continue;
                    };
                    let mut base = vec![0x00; 223];
                    for m in definition.fields {
                        if let Some(value) = m.match_value {
                            set(
                                &mut base,
                                m.bit_offset.into(),
                                m.bit_length.into(),
                                value as u64,
                            );
                        }
                    }
                    // One step: a value within every limit, told apart from none.
                    set(&mut base, f.bit_offset.into(), f.bit_length.into(), 1);
                    let width = u32::from(reference.bit_length).min(4);
                    let read = |code: u64| {
                        let mut with = base.clone();
                        let offset = usize::from(reference.bit_offset);
                        set(&mut with, offset, reference.bit_length.into(), code);
                        judged(pgn, definition, f, &with, unknown as u64, 1)
                    };
                    if !(0..1 << width).any(|code| matches!(read(code), Some((false, _)))) {
                        continue;
                    }
                    for code in 0..1u64 << width {
                        if let Some((dropped, refused)) = read(code)
                            && dropped != refused
                        {
                            unexplained.push(format!(
                                "{pgn} {} under {} {code}: dropped {dropped}",
                                f.id, reference.id
                            ));
                        }
                    }
                }
            }
        }
    }
    assert!(unexplained.is_empty(), "{unexplained:#?}");
}
