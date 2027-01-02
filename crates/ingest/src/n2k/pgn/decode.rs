//! Reading the fields of a fixed-layout PGN (SPEC-0027).
//!
//! The definitions are generated into `fields.rs`; this file reads a payload with them. Nothing here
//! panics: a field that does not fit in the payload is `Unknown`, and the number of repetitions of a
//! repeating set is bounded by the payload and by [`MAX_REPEATS`].

use super::{Definition, FieldInfo, FieldKind, Names, Repeat, definitions};

pub(super) mod j1939;

/// The most repetitions of a repeating set that [`decode`] returns (SPEC-0027 Decision 4).
pub const MAX_REPEATS: usize = 255;

/// The widest field counted in ones that is read as a quantity: an `f64` holds integers up to 2^53
/// exactly (Decision 2).
const MAX_QUANTITY_BITS: u16 = 52;

/// What one field holds.
#[derive(Debug, Clone, PartialEq)]
pub enum Value<'a> {
    /// A quantity: the raw number times the resolution plus the offset, in the field's unit
    /// (converted to SI when the unit is known to [`to_si`]).
    Number(f64),
    /// A number that names something and is not a quantity: a lookup, an MMSI, a PGN, an address, or
    /// a field too wide or too oddly placed to be a quantity.
    Code(u64),
    /// Bytes that are kept as they are.
    Bytes(&'a [u8]),
    /// Text, without its padding.
    Text(String),
    /// Not available: the raw value says so, or the payload ends before the field does.
    Unknown,
    /// The raw value says the real value is out of range.
    OutOfRange,
    /// The raw value is reserved.
    Reserved,
    /// A rule does not take the value (SPEC-0140).
    Refused(Refusal),
}

/// Why a rule does not take a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Outside the field's limits.
    Range,
    /// The reference it is measured from is in error or not known.
    Reference,
    /// The other half of a pair is missing.
    Pair,
}

/// One field of a decoded message.
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedField<'a> {
    /// The field's definition.
    pub info: &'static FieldInfo,
    /// 0 outside a repeating set; inside it, the index of the repetition.
    pub repetition: usize,
    /// 0 outside a set inside a repeating set; inside it, the index in that repetition (SPEC-0177).
    pub inner: usize,
    /// What the field holds.
    pub value: Value<'a>,
    /// The unit of a [`Value::Number`] after conversion; the database's unit otherwise.
    pub unit: &'static str,
}

/// A decoded message. The values of a group function (SPEC-0093) carry the descriptions of the fields of
/// the PGN it names, not of this definition; each follows the number that names it.
#[derive(Debug, Clone, PartialEq)]
pub struct Decoded<'a> {
    /// The definition that was used.
    pub definition: &'static Definition,
    /// The fields, in order; reserved and spare fields are not listed.
    pub fields: Vec<DecodedField<'a>>,
}

/// The name of a number or bit in a table sorted by it.
fn name_in<K: Ord + Copy>(table: &[(K, &'static str)], key: K) -> Option<&'static str> {
    let at = table.binary_search_by_key(&key, |(k, _)| *k).ok()?;
    table.get(at).map(|(_, name)| *name)
}

/// The description a key table has for a number.
fn key_in(table: &'static [(u64, FieldInfo)], key: u64) -> Option<&'static FieldInfo> {
    let at = table.binary_search_by_key(&key, |(k, _)| *k).ok()?;
    table.get(at).map(|(_, entry)| entry)
}

impl DecodedField<'_> {
    /// The set bits of a bit lookup, lowest first, each with its name when the database has one.
    /// Empty for every other field and for a value that is not known.
    pub fn set_bits(&self) -> impl Iterator<Item = (u8, Option<&'static str>)> {
        let (bits, table) = match (&self.value, self.info.names) {
            (Value::Code(code), Names::Bits(table)) => (*code, table),
            _ => (0, &[][..]),
        };
        (0..64u8)
            .filter(move |bit| (bits >> bit) & 1 == 1)
            .map(move |bit| (bit, name_in(table, bit)))
    }
}

impl Decoded<'_> {
    /// The name of a lookup field of this message, by its number; `None` when the field is not a
    /// lookup, its value is not known or the database has no name for it.
    pub fn name(&self, field: &DecodedField<'_>) -> Option<&'static str> {
        let Value::Code(code) = field.value else {
            return None;
        };
        match field.info.names {
            Names::Values(table) => name_in(table, code),
            Names::Indirect { by, names } => {
                // A field that a group function read is another definition's (SPEC-0093), where `by`
                // counts other fields.
                let mine = self
                    .definition
                    .fields
                    .iter()
                    .any(|f| core::ptr::eq(f, field.info));
                if !mine {
                    return None;
                }
                let other = self
                    .definition
                    .fields
                    .get(usize::from(by).checked_sub(1)?)?;
                let same = |f: &&DecodedField<'_>| core::ptr::eq(f.info, other);
                let found = self
                    .fields
                    .iter()
                    .filter(same)
                    .find(|f| f.repetition == field.repetition)
                    // The other field does not repeat.
                    .or_else(|| self.fields.iter().find(same))?;
                let Value::Code(first) = found.value else {
                    return None;
                };
                name_in(names, (first, code))
            }
            Names::Keys(table) => key_in(table, code).map(|entry| entry.name),
            Names::Unnamed | Names::Bits(_) => None,
        }
    }
}

/// The bits of `payload` as an integer: bit 0 is the least significant bit of byte 0 and the value
/// is little-endian. `None` when the field has no bits, has more than 64, or ends past the payload.
pub fn read_bits(
    payload: &[u8],
    bit_offset: usize,
    bit_length: usize,
    signed: bool,
) -> Option<i128> {
    if bit_length == 0 || bit_length > 64 {
        return None;
    }
    let end = bit_offset.checked_add(bit_length)?;
    if end > payload.len().saturating_mul(8) {
        return None;
    }
    let first = bit_offset / 8;
    let last = (end - 1) / 8;
    // At most nine bytes (64 bits that start inside a byte): they fit in a u128.
    let mut gathered: u128 = 0;
    for (index, byte) in payload[first..=last].iter().enumerate() {
        gathered += u128::from(*byte) * (1u128 << (8 * index));
    }
    let mask = (1u128 << bit_length) - 1;
    let raw = (gathered >> (bit_offset % 8)) & mask;
    let value = i128::try_from(raw).ok()?;
    if signed && (raw >> (bit_length - 1)) & 1 == 1 {
        Some(value - (1i128 << bit_length))
    } else {
        Some(value)
    }
}

/// The factor that converts a unit of the database to SI, and the SI unit. `None` for a unit the
/// table does not know (SPEC-0027 criterion 9).
pub fn to_si(unit: &str) -> Option<(f64, &'static str)> {
    use core::f64::consts::PI;
    Some(match unit {
        "deg" => (PI / 180.0, "rad"),
        "semi-circle" => (PI, "rad"),
        "semi-circle/s" => (PI, "rad/s"),
        "%" => (0.01, "ratio"),
        "L" => (0.001, "m3"),
        "L/h" => (0.001 / 3600.0, "m3/s"),
        "km/h" => (1.0 / 3.6, "m/s"),
        "kWh" => (3_600_000.0, "J"),
        "Ah" => (3600.0, "C"),
        "rpm" => (PI / 30.0, "rad/s"),
        "Pa/hr" => (1.0 / 3600.0, "Pa/s"),
        "m" => (1.0, "m"),
        "s" => (1.0, "s"),
        "rad" => (1.0, "rad"),
        "rad/s" => (1.0, "rad/s"),
        "V" => (1.0, "V"),
        "A" => (1.0, "A"),
        "K" => (1.0, "K"),
        "Pa" => (1.0, "Pa"),
        "m/s" => (1.0, "m/s"),
        // J1939 (SPEC-0176).
        "r" => (2.0 * PI, "rad"),
        "cP" => (0.001, "Pa.s"),
        "g/cm3" => (1000.0, "kg/m3"),
        "kg/h" => (1.0 / 3600.0, "kg/s"),
        "km/L" => (1.0e6, "m/m3"),
        // Not in the database: the project's supplement gives it (SPEC-0057).
        "m/s2" => (1.0, "m/s2"),
        "W" => (1.0, "W"),
        "Hz" => (1.0, "Hz"),
        "T" => (1.0, "T"),
        "dB" => (1.0, "dB"),
        "VA" => (1.0, "VA"),
        "VAR" => (1.0, "VAR"),
        "Cos Phi" => (1.0, "Cos Phi"),
        "ppm" => (1.0, "ppm"),
        "ppt" => (1.0, "ppt"),
        "m/m" => (1.0, "m/m"),
        "s/s" => (1.0, "s/s"),
        "sqrt(m)" => (1.0, "sqrt(m)"),
        "d" => (1.0, "d"),
        _ => return None,
    })
}

/// Decodes a payload with the first definition of the number whose match fields all equal the
/// payload's. `None` when the number has no fixed-layout definition or none of them matches.
pub fn decode(pgn: u32, payload: &[u8]) -> Option<Decoded<'_>> {
    let definition = definitions(pgn).iter().find(|d| matches(d, payload))?;
    Some(read(definition, payload))
}

/// Reads a payload with one definition.
pub(super) fn read<'a>(definition: &'static Definition, payload: &'a [u8]) -> Decoded<'a> {
    if definition
        .fields
        .iter()
        .any(|f| f.kind == FieldKind::Variable)
    {
        return read_group(definition, payload);
    }
    if definition.is_variable() {
        return read_variable(definition, payload);
    }
    if let Some(inner) = definition.repeat.and_then(|r| r.inner) {
        return read_nested(definition, inner, payload);
    }
    let mut fields = Vec::new();
    let (plain, set, _) = split(definition);
    for info in plain {
        push(&mut fields, info, payload, 0, 0);
    }
    if let (Some(repeat), Some(first)) = (definition.repeat, set.first()) {
        let width: usize = set.iter().map(|f| usize::from(f.bit_length)).sum();
        let start = usize::from(first.bit_offset);
        let fit = payload
            .len()
            .saturating_mul(8)
            .saturating_sub(start)
            .checked_div(width)
            .unwrap_or(0);
        let count = repeat
            .count_field
            .and_then(|order| definition.fields.get(usize::from(order).checked_sub(1)?))
            .and_then(|info| match raw_value(info, payload, 0) {
                Raw::Number(n) => usize::try_from(n).ok(),
                _ => None,
            })
            .unwrap_or(fit);
        for repetition in 0..count.min(fit).min(MAX_REPEATS) {
            for info in set {
                push(&mut fields, info, payload, repetition * width, repetition);
            }
        }
    }
    let mut decoded = Decoded { definition, fields };
    if super::is_j1939(definition.pgn) {
        j1939::apply(&mut decoded, payload);
    }
    decoded
}

/// Reads a definition with a set inside its repeating set (SPEC-0177), repetition by repetition: each
/// is as long as its count says. A record or a count that is cut ends the walk, and so does a count
/// that is no number or more than [`MAX_REPEATS`] records, which leave the next start unknown.
fn read_nested<'a>(
    definition: &'static Definition,
    inner: &'static Repeat,
    payload: &'a [u8],
) -> Decoded<'a> {
    let mut fields = Vec::new();
    let (plain, set, _) = split(definition);
    for info in plain {
        push(&mut fields, info, payload, 0, 0);
    }
    let in_head = definition.repeat.map_or(0, |outer| {
        usize::from(inner.start_field.saturating_sub(outer.start_field))
    });
    let (head, record) = set.split_at(in_head.min(set.len()));
    let width = |part: &[FieldInfo]| {
        part.iter()
            .map(|f| usize::from(f.bit_length))
            .sum::<usize>()
    };
    let (head_width, record_width) = (width(head), width(record));
    let start = head.first().map_or(0, |f| usize::from(f.bit_offset));
    let counter = inner
        .count_field
        .and_then(|order| definition.fields.get(usize::from(order).checked_sub(1)?));
    let Some(counter) = counter else {
        return Decoded { definition, fields };
    };
    let end = payload.len().saturating_mul(8);
    let mut bit = start;
    for repetition in 0..MAX_REPEATS {
        if bit + head_width > end {
            break;
        }
        let Raw::Number(count) = raw_value(counter, payload, bit - start) else {
            break;
        };
        let Ok(count) = usize::try_from(count) else {
            break;
        };
        for info in head {
            push(&mut fields, info, payload, bit - start, repetition);
        }
        bit += head_width;
        for index in 0..count.min(MAX_REPEATS) {
            if bit + record_width > end {
                return Decoded { definition, fields };
            }
            // The fields of the first record are at their offsets after the head of the first table.
            let shift = bit - start - head_width;
            for info in record {
                let before = fields.len();
                push(&mut fields, info, payload, shift, repetition);
                if let Some(field) = fields.get_mut(before) {
                    field.inner = index;
                }
            }
            bit += record_width;
        }
        if count > MAX_REPEATS {
            break;
        }
    }
    Decoded { definition, fields }
}

/// The fields before the repeating set, the fields of the set and the fields after it.
type Parts = (
    &'static [FieldInfo],
    &'static [FieldInfo],
    &'static [FieldInfo],
);

fn split(definition: &'static Definition) -> Parts {
    let all = definition.fields;
    match definition.repeat {
        Some(repeat) => {
            let start = usize::from(repeat.start_field)
                .saturating_sub(1)
                .min(all.len());
            let (plain, rest) = all.split_at(start);
            let (set, after) = rest.split_at(usize::from(repeat.size).min(rest.len()));
            (plain, set, after)
        }
        None => (all, &all[..0], &all[..0]),
    }
}

/// Where the reader of a variable definition is (SPEC-0042): a position in bits that only moves
/// forward, and whether it was lost (a field that cannot be read leaves no way to find the next one).
#[derive(Default)]
struct Cursor {
    bit: usize,
    lost: bool,
}

/// Reads a payload with a definition that has fields of variable length: the fields in order from a
/// cursor, and a repeating set repetition by repetition. A repetition that is cut by the end of the
/// payload is not returned.
fn read_variable<'a>(definition: &'static Definition, payload: &'a [u8]) -> Decoded<'a> {
    let mut fields = Vec::new();
    let (plain, set, after) = split(definition);
    let mut cursor = Cursor::default();
    for info in plain {
        step(&mut fields, definition, info, payload, &mut cursor, 0);
    }
    if let (Some(repeat), false) = (definition.repeat, set.is_empty()) {
        let counted = repeat
            .count_field
            .and_then(|order| definition.fields.get(usize::from(order).checked_sub(1)?))
            .and_then(|counter| fields.iter().find(|f| core::ptr::eq(f.info, counter)))
            .and_then(|f| match f.value {
                // Every count field of the table is a plain number (SPEC-0042 criterion 2).
                Value::Number(n) => Some(n as usize),
                _ => None,
            });
        // The fields after a set are found only when every repetition before them is (SPEC-0091
        // criterion 9).
        let wanted = match counted {
            Some(n) if after.is_empty() || n <= MAX_REPEATS => n.min(MAX_REPEATS),
            None if after.is_empty() => MAX_REPEATS,
            _ => {
                cursor.lost = true;
                0
            }
        };
        for repetition in 0..wanted {
            let (kept, from) = (fields.len(), cursor.bit);
            for info in set {
                step(
                    &mut fields,
                    definition,
                    info,
                    payload,
                    &mut cursor,
                    repetition,
                );
            }
            if cursor.lost || cursor.bit > payload.len().saturating_mul(8) {
                fields.truncate(kept);
                cursor.lost = true;
                break;
            }
            if cursor.bit == from {
                break;
            }
        }
    }
    for info in after {
        step(&mut fields, definition, info, payload, &mut cursor, 0);
    }
    Decoded { definition, fields }
}

/// Whether a PGN is one that each manufacturer lays out for itself.
pub(super) fn is_proprietary(pgn: u64) -> bool {
    matches!(pgn, 61_184 | 65_280..=65_535 | 126_720 | 130_816..=131_071)
}

/// The one definition of a PGN that a group function speaks of: of a proprietary number, the one of its
/// manufacturer and industry. `None` when there is no such one or more than one.
fn named_definition(
    pgn: u64,
    manufacturer: Option<u64>,
    industry: Option<u64>,
) -> Option<&'static Definition> {
    let wanted = |d: &Definition, id: &str| {
        let field = d.fields.iter().find(|f| f.id == id)?;
        u64::try_from(field.match_value?).ok()
    };
    // A definition that names no manufacturer is nobody's in particular, so it is not the one of this
    // one; the industry may be left open.
    let mut found = definitions(u32::try_from(pgn).ok()?).iter().filter(|d| {
        !is_proprietary(pgn)
            || (manufacturer.is_some()
                && wanted(d, "manufacturerCode") == manufacturer
                && wanted(d, "industryCode").is_none_or(|of| industry == Some(of)))
    });
    let one = found.next()?;
    found.next().is_none().then_some(one)
}

/// The field of a place in the definition of a PGN that a group function speaks of. The first three fields
/// of a proprietary PGN (manufacturer, reserved, industry) are laid out the same in every definition.
pub(super) fn named_field(
    pgn: u64,
    manufacturer: Option<u64>,
    industry: Option<u64>,
    at: usize,
) -> Option<&'static FieldInfo> {
    match named_definition(pgn, manufacturer, industry) {
        Some(definition) => definition.fields.get(at),
        None if is_proprietary(pgn) && at < 3 => definitions(u32::try_from(pgn).ok()?)
            .first()?
            .fields
            .get(at),
        None => None,
    }
}

/// Reads a group function (SPEC-0093): the header, then the pairs of the number of a field of the named
/// PGN and its value, as many as their counts say. A value whose width cannot be known ends it.
fn read_group<'a>(definition: &'static Definition, payload: &'a [u8]) -> Decoded<'a> {
    let mut fields = Vec::new();
    let mut cursor = Cursor::default();
    let all = definition.fields;
    let sets = all
        .iter()
        .position(|f| f.kind == FieldKind::FieldIndex)
        .unwrap_or(all.len());
    let code_of = |fields: &[DecodedField<'_>], id: &str| {
        fields
            .iter()
            .find_map(|f| match (f.info.id == id, &f.value) {
                (true, Value::Code(code)) => Some(*code),
                _ => None,
            })
    };
    let mut proprietary = false;
    let mut after_manufacturer = false;
    for info in &all[..sets] {
        // These are there only for a proprietary PGN.
        let conditional = matches!(info.id, "manufacturerCode" | "industryCode")
            || (after_manufacturer && info.kind == FieldKind::Reserved);
        after_manufacturer = info.id == "manufacturerCode";
        if conditional && !proprietary {
            continue;
        }
        step(&mut fields, definition, info, payload, &mut cursor, 0);
        if info.id == "pgn" {
            proprietary = code_of(&fields, "pgn").is_some_and(is_proprietary);
        }
    }
    let pgn = code_of(&fields, "pgn");

    let rest = &all[sets..];
    let selections = rest.iter().take_while(|f| f.id.starts_with("selection"));
    let (selections, parameters) = rest.split_at(selections.count());
    let counted = |fields: &[DecodedField<'_>], id: &str| {
        fields
            .iter()
            .find_map(|f| match (f.info.id == id, &f.value) {
                (true, Value::Number(n)) => Some((*n as usize).min(MAX_REPEATS)),
                _ => None,
            })
            .unwrap_or(0)
    };
    let pairs = [
        (selections, counted(&fields, "numberOfSelectionPairs")),
        (parameters, counted(&fields, "numberOfParameters")),
    ];
    for (set, count) in pairs {
        for repetition in 0..count {
            for info in set {
                // A number without its value is followed by a value that is unknown.
                let ended = cursor.bit >= payload.len().saturating_mul(8);
                if cursor.lost || (ended && info.kind != FieldKind::Variable) {
                    return Decoded { definition, fields };
                }
                if info.kind != FieldKind::Variable {
                    step(
                        &mut fields,
                        definition,
                        info,
                        payload,
                        &mut cursor,
                        repetition,
                    );
                    continue;
                }
                let field = match fields.last().map(|f| &f.value) {
                    Some(Value::Code(number)) => usize::try_from(*number)
                        .ok()
                        .and_then(|number| number.checked_sub(1))
                        .and_then(|at| {
                            // A read or write names the manufacturer in its header, a request or a
                            // command among its parameters.
                            let manufacturer = code_of(&fields, "manufacturerCode");
                            let industry = code_of(&fields, "industryCode");
                            named_field(pgn?, manufacturer, industry, at)
                        }),
                    _ => None,
                };
                let field_or_value = field.unwrap_or(info);
                let at = cursor.bit;
                let (mut value, unit) = named_value(field_or_value, payload, &mut cursor);
                let of_j1939 = pgn
                    .and_then(|pgn| u32::try_from(pgn).ok())
                    .is_some_and(super::is_j1939);
                if of_j1939 {
                    let bits = usize::from(field_or_value.bit_length);
                    let raw = read_bits(payload, at, bits, false);
                    if let Some(none) = raw.and_then(|r| j1939::no_value(field_or_value, r)) {
                        value = none;
                    }
                }
                fields.push(DecodedField {
                    info: field_or_value,
                    repetition,
                    inner: 0,
                    value,
                    unit,
                });
            }
        }
    }
    Decoded { definition, fields }
}

/// The value of a field of another PGN, at the cursor: its width rounded up to whole bytes, as canboat
/// reads it.
fn named_value<'a>(
    info: &'static FieldInfo,
    payload: &'a [u8],
    cursor: &mut Cursor,
) -> (Value<'a>, &'static str) {
    if matches!(info.kind, FieldKind::StringLau | FieldKind::StringLz) {
        return match string_at(info.kind, payload, cursor.bit) {
            Some((value, next)) => {
                cursor.bit = next;
                (value, info.unit)
            }
            None => lose(cursor, info),
        };
    }
    let length = usize::from(info.bit_length);
    let end = cursor.bit.saturating_add(length);
    let unsized_kind = matches!(info.kind, FieldKind::DynamicValue | FieldKind::Variable);
    if length == 0 || unsized_kind || end > payload.len().saturating_mul(8) {
        return lose(cursor, info);
    }
    let mut read = *info;
    read.bit_offset = 0;
    let value = value_of(&read, payload, cursor.bit);
    cursor.bit += length.div_ceil(8) * 8;
    value
}

/// Reads one field of a variable definition at the cursor and moves the cursor past it.
fn step<'a>(
    out: &mut Vec<DecodedField<'a>>,
    definition: &'static Definition,
    info: &'static FieldInfo,
    payload: &'a [u8],
    cursor: &mut Cursor,
    repetition: usize,
) {
    let hidden = matches!(info.kind, FieldKind::Reserved | FieldKind::Spare);
    let mut described = info;
    let (value, unit) = if cursor.lost {
        (Value::Unknown, info.unit)
    } else if matches!(info.kind, FieldKind::StringLau | FieldKind::StringLz) {
        match string_at(info.kind, payload, cursor.bit) {
            Some((value, next)) => {
                cursor.bit = next;
                (value, info.unit)
            }
            None => lose(cursor, info),
        }
    } else if info.kind == FieldKind::Binary && info.bit_length == 0 {
        // The count is the field just before; the resolution says how many bits each one is.
        let bits = match out.last().map(|f| &f.value) {
            Some(Value::Number(n)) => Some((*n * info.resolution) as usize),
            _ => None,
        };
        match bits.and_then(|bits| bytes_at(payload, cursor.bit, bits.div_ceil(8))) {
            Some(bytes) => {
                cursor.bit += bytes.len() * 8;
                (Value::Bytes(bytes), info.unit)
            }
            None => lose(cursor, info),
        }
    } else if info.kind == FieldKind::DynamicValue {
        let (entry, value) = value_of_key(out, definition, info, payload, cursor, repetition);
        described = entry;
        value
    } else {
        // Before the first variable field the cursor is where the table says; after it the table has
        // no offset.
        let shift = cursor.bit.saturating_sub(usize::from(info.bit_offset));
        cursor.bit = cursor.bit.saturating_add(usize::from(info.bit_length));
        value_of(info, payload, shift)
    };
    if !hidden {
        out.push(DecodedField {
            info: described,
            repetition,
            inner: 0,
            value,
            unit,
        });
    }
}

/// The field cannot be read, so the fields after it cannot be found.
fn lose<'a>(cursor: &mut Cursor, info: &FieldInfo) -> (Value<'a>, &'static str) {
    cursor.lost = true;
    (Value::Unknown, info.unit)
}

/// Whole bytes that start at a bit position, which has to be a byte boundary.
fn bytes_at(payload: &[u8], bit: usize, length: usize) -> Option<&[u8]> {
    if !bit.is_multiple_of(8) {
        return None;
    }
    payload.get(bit / 8..(bit / 8).checked_add(length)?)
}

/// The value of a key (SPEC-0091 criteria 4 to 8): the description it is read with, which is the key's
/// when the table has it and the definition's otherwise, and what it holds.
fn value_of_key<'a>(
    out: &[DecodedField<'a>],
    definition: &'static Definition,
    info: &'static FieldInfo,
    payload: &'a [u8],
    cursor: &mut Cursor,
    repetition: usize,
) -> (&'static FieldInfo, (Value<'a>, &'static str)) {
    let mine = || out.iter().rev().filter(|f| f.repetition == repetition);
    let entry = mine().find_map(|f| match (f.info.names, &f.value) {
        (Names::Keys(table), Value::Code(key)) => key_in(table, *key),
        _ => None,
    });
    let described = entry.unwrap_or(info);
    let rest = payload.len().saturating_mul(8).saturating_sub(cursor.bit);
    let width = match mine().find(|f| f.info.kind == FieldKind::DynamicLength) {
        Some(length) => {
            let between = between(definition, info);
            match length.value {
                Value::Code(n) => usize::try_from(n)
                    .ok()
                    .and_then(|n| n.checked_sub(between))
                    .map(|bytes| bytes.saturating_mul(8)),
                _ => None,
            }
        }
        None => Some(entry.map_or(rest, |e| usize::from(e.bit_length))),
    };
    let Some(width) = width.filter(|width| *width <= rest) else {
        return (described, lose(cursor, described));
    };
    let start = cursor.bit;
    cursor.bit += width;
    if width == 0 {
        return (described, (Value::Unknown, described.unit));
    }
    let as_bytes = || match bytes_at(payload, start, width / 8) {
        Some(bytes) if width.is_multiple_of(8) => Value::Bytes(bytes),
        _ => Value::Unknown,
    };
    let value = match entry {
        Some(entry) if entry.kind == FieldKind::StringFix => {
            let value = match bytes_at(payload, start, width / 8) {
                Some(bytes) if width.is_multiple_of(8) => Value::Text(text(bytes)),
                _ => Value::Unknown,
            };
            (value, described.unit)
        }
        Some(entry) if width <= 64 => {
            // `width` is at most 64.
            let read = sized(entry, width as u16);
            match top_of_64_bits(&read, payload, start) {
                Some(none) => (none, described.unit),
                None => value_of(&read, payload, start),
            }
        }
        _ => (as_bytes(), described.unit),
    };
    (described, value)
}

/// The bytes of the fields between a record's length and its value, which the length counts.
pub(super) fn between(definition: &Definition, value: &FieldInfo) -> usize {
    let at = definition
        .fields
        .iter()
        .position(|f| core::ptr::eq(f, value))
        .unwrap_or(0);
    definition.fields[..at]
        .iter()
        .rev()
        .take_while(|f| f.kind != FieldKind::DynamicLength)
        .map(|f| usize::from(f.bit_length) / 8)
        .sum()
}

/// An unsigned value of 64 bits has its no-value numbers past what the specials of a field can hold.
fn top_of_64_bits<'a>(read: &FieldInfo, payload: &[u8], start: usize) -> Option<Value<'a>> {
    let counted = matches!(
        read.kind,
        FieldKind::Number | FieldKind::Duration | FieldKind::Lookup
    );
    if !counted || read.signed || read.bit_length != 64 {
        return None;
    }
    let raw = read_bits(payload, start, 64, false)?;
    match i128::from(u64::MAX) - raw {
        0 => Some(Value::Unknown),
        1 => Some(Value::OutOfRange),
        2 => Some(Value::Reserved),
        _ => None,
    }
}

/// A key's description at the width that is read, with the values at the top of that width that mean
/// there is none (SPEC-0091 criterion 6, canboat's rule).
pub(super) fn sized(entry: &FieldInfo, bits: u16) -> FieldInfo {
    let mut read = *entry;
    read.bit_length = bits;
    let special = matches!(
        entry.kind,
        FieldKind::Number | FieldKind::Duration | FieldKind::Lookup
    );
    if special && (2..=64).contains(&bits) {
        let top = (1u128 << (bits - u16::from(entry.signed))) - 1;
        let below = |n: u128, least: u16| {
            (bits >= least)
                .then(|| i64::try_from(top - n).ok())
                .flatten()
        };
        read.unknown = below(0, 2);
        read.out_of_range = below(1, 4);
        read.reserved = below(2, 8);
    }
    read
}

/// A string whose length is in the payload, read at a bit position, and the position after it. `None`
/// when it cannot be read and the fields after it cannot be found (SPEC-0042 criteria 3, 4 and 6); a
/// control byte that is not known gives `Value::Unknown` and a position, since the length is known.
fn string_at<'a>(kind: FieldKind, payload: &[u8], bit: usize) -> Option<(Value<'a>, usize)> {
    if !bit.is_multiple_of(8) {
        return None;
    }
    let at = bit / 8;
    let length = usize::from(*payload.get(at)?);
    if kind == FieldKind::StringLz {
        let characters = payload.get(at + 1..=at + length)?;
        // The zero byte that ends it is skipped; a payload that ends before it is still read.
        let end = at + 1 + length;
        let next = if end < payload.len() { end + 1 } else { end };
        return Some((Value::Text(text(characters)), next * 8));
    }
    if length < 2 {
        return None;
    }
    let whole = payload.get(at..at + length)?;
    let characters = whole.get(2..)?;
    let value = match whole.get(1)? {
        1 => Value::Text(text(characters)),
        0 => Value::Text(text_utf16(characters)),
        _ => Value::Unknown,
    };
    Some((value, (at + length) * 8))
}

fn matches(definition: &Definition, payload: &[u8]) -> bool {
    definition.fields.iter().all(|info| match info.match_value {
        None => true,
        Some(wanted) => {
            read_bits(
                payload,
                usize::from(info.bit_offset),
                usize::from(info.bit_length),
                info.signed,
            ) == Some(i128::from(wanted))
        }
    })
}

fn push<'a>(
    out: &mut Vec<DecodedField<'a>>,
    info: &'static FieldInfo,
    payload: &'a [u8],
    shift: usize,
    repetition: usize,
) {
    if matches!(info.kind, FieldKind::Reserved | FieldKind::Spare) {
        return;
    }
    let (value, unit) = value_of(info, payload, shift);
    out.push(DecodedField {
        info,
        repetition,
        inner: 0,
        value,
        unit,
    });
}

/// A field's raw integer, or why there is none.
enum Raw {
    Number(i128),
    Missing,
    Special(Special),
}

#[derive(Clone, Copy)]
enum Special {
    Unknown,
    OutOfRange,
    Reserved,
}

fn raw_value(info: &FieldInfo, payload: &[u8], shift: usize) -> Raw {
    let offset = usize::from(info.bit_offset).saturating_add(shift);
    let Some(raw) = read_bits(payload, offset, usize::from(info.bit_length), info.signed) else {
        return Raw::Missing;
    };
    let is = |special: Option<i64>| special.is_some_and(|s| i128::from(s) == raw);
    if is(info.unknown) {
        Raw::Special(Special::Unknown)
    } else if is(info.out_of_range) {
        Raw::Special(Special::OutOfRange)
    } else if is(info.reserved) {
        Raw::Special(Special::Reserved)
    } else {
        Raw::Number(raw)
    }
}

fn value_of<'a>(info: &FieldInfo, payload: &'a [u8], shift: usize) -> (Value<'a>, &'static str) {
    let offset = usize::from(info.bit_offset).saturating_add(shift);
    let length = usize::from(info.bit_length);
    let aligned = offset % 8 == 0 && length % 8 == 0;
    match info.kind {
        FieldKind::Binary | FieldKind::IsoName | FieldKind::StringFix if aligned => {
            let bytes = payload.get(offset / 8..(offset + length) / 8);
            let value = match (bytes, info.kind) {
                (None, _) => Value::Unknown,
                (Some(bytes), FieldKind::StringFix) => Value::Text(text(bytes)),
                (Some(bytes), _) => Value::Bytes(bytes),
            };
            (value, info.unit)
        }
        FieldKind::Float => in_si(float(info, payload, offset), info.unit),
        _ => {
            let value = match raw_value(info, payload, shift) {
                Raw::Missing => Value::Unknown,
                Raw::Special(Special::Unknown) => Value::Unknown,
                Raw::Special(Special::OutOfRange) => Value::OutOfRange,
                Raw::Special(Special::Reserved) => Value::Reserved,
                Raw::Number(raw) => number_or_code(info, raw),
            };
            in_si(value, info.unit)
        }
    }
}

fn number_or_code<'a>(info: &FieldInfo, raw: i128) -> Value<'a> {
    let quantity = matches!(
        info.kind,
        FieldKind::Number | FieldKind::Duration | FieldKind::Time | FieldKind::Date
    );
    // A wide field with a resolution is a measurement (129029 counts latitude in 1e-16 degrees on 64
    // bits, and `f64` keeps 1e-15); a wide field counted in ones is a counter whose every bit matters.
    if quantity && (info.bit_length <= MAX_QUANTITY_BITS || info.resolution != 1.0) {
        Value::Number(raw as f64 * info.resolution + info.offset)
    } else {
        // Wrapping is the point: a 64-bit signed field keeps its two's complement bits.
        Value::Code(raw as u64)
    }
}

fn float<'a>(info: &FieldInfo, payload: &[u8], offset: usize) -> Value<'a> {
    let Some(raw) = read_bits(payload, offset, usize::from(info.bit_length), false) else {
        return Value::Unknown;
    };
    let number = match info.bit_length {
        32 => f64::from(f32::from_bits(raw as u32)),
        64 => f64::from_bits(raw as u64),
        _ => return Value::Unknown,
    };
    let scaled = number * info.resolution + info.offset;
    if scaled.is_finite() {
        Value::Number(scaled)
    } else {
        Value::OutOfRange
    }
}

/// A string without the padding a sender adds at its end: UTF-8 when the bytes are well formed UTF-8
/// and ISO 8859-1 otherwise (SPEC-0042 Decision 3).
fn text(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .rposition(|b| !matches!(b, 0x00 | 0xFF | b'@'))
        .map_or(0, |i| i + 1);
    let body = &bytes[..end];
    match core::str::from_utf8(body) {
        Ok(text) => text.to_owned(),
        Err(_) => body.iter().map(|b| char::from(*b)).collect(),
    }
}

/// UTF-16, little-endian, without its padding; a lone surrogate becomes U+FFFD. An odd last byte is
/// dropped.
fn text_utf16(bytes: &[u8]) -> String {
    let units = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair));
    let decoded: String = char::decode_utf16(units)
        .map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect();
    decoded.trim_end_matches(['\0', '\u{ffff}', '@']).to_owned()
}

/// Converts a quantity to SI when its unit is known; anything else keeps the database's unit.
fn in_si<'a>(value: Value<'a>, unit: &'static str) -> (Value<'a>, &'static str) {
    match (value, unit) {
        (Value::Number(n), unit) => match to_si(unit) {
            Some((factor, si)) => (Value::Number(n * factor), si),
            None => (Value::Number(n), unit),
        },
        other => other,
    }
}

#[cfg(test)]
mod tests;
