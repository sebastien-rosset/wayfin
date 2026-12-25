//! SPEC-0140, criterion 2: for every quantity a hand-written decoder keeps or drops, the declared rules
//! keep or refuse the same raw values. Each difference is listed with its reason.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;

use ingest::n2k::pgn::{Definition, FieldInfo, FieldKind, Value, decode, definitions};
use ingest::n2k::rules;
use ingest::n2k::typed::typed;

#[path = "n2k_payloads/mod.rs"]
#[allow(dead_code)]
mod n2k_payloads;
use n2k_payloads::{NUMBERS, edges, set};

/// Where the rules and a hand-written decoder differ on purpose: (PGN, field, reason).
const DIFFERENT: &[(u32, &str, &str)] = &[];

fn quantity(f: &FieldInfo) -> bool {
    matches!(
        f.kind,
        FieldKind::Number | FieldKind::Duration | FieldKind::Time | FieldKind::Date
    ) && f.match_value.is_none()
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
            for f in definition.fields.iter().filter(|f| quantity(f)) {
                let Some(unknown) = f.unknown else { continue };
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
