//! Writing the payload of a definition from field values (SPEC-0149), with the tables that
//! [`super::decode`] reads.

use core::ops::RangeInclusive;

use super::decode::{between, is_proprietary, j1939, named_field, sized};
use super::{
    Definition, FieldInfo, FieldKind, MAX_REPEATS, Names, Refusal, Repeat, Transmission, Value,
    decode, lookup, to_si,
};
use crate::n2k::{MAX_PAYLOAD_LEN, rules};

/// What one frame holds, and what the ISO transport protocol holds.
const SINGLE_LEN: usize = 8;
const ISO_LEN: usize = 1785;

/// The widest field counted in ones that is read as a quantity, as in the reader.
const MAX_QUANTITY_BITS: u16 = 52;

/// A value for one field of a definition.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldValue<'a> {
    /// The field's identifier in the database. The values of a group function are `value` and
    /// `selectionValue`, whatever field they are of.
    pub id: &'a str,
    /// 0 outside a repeating set; inside it, the index of the repetition.
    pub repetition: usize,
    /// 0 outside a set inside a repeating set; inside it, the index in that repetition (SPEC-0177).
    pub inner: usize,
    /// What the field holds, a quantity in SI units.
    pub value: Value<'a>,
}

/// Why a payload is not written. Each names the field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EncodeError {
    /// The definition has no such field, or not in that repetition.
    NoSuchField(String),
    /// The field has no code for "not available", so it has to be given.
    Missing(&'static str),
    /// The value is of another type than the field holds.
    WrongType(&'static str),
    /// Outside the field's limits, too large for it, not finite, or one of its special codes.
    Range(&'static str),
    /// The same field and repetition has two values.
    Twice(String),
    /// A repetition, or one of the set inside it, before the last one has no value.
    Gap(usize),
    /// The reader would not take the value (SPEC-0140).
    Refused(&'static str, Refusal),
    /// Longer than the way the number is sent carries.
    TooLong,
    /// These values would be read as another definition of the number.
    OtherDefinition(&'static str),
    /// Another value than the one that tells this definition from the others.
    Match(&'static str),
    /// The width of the value cannot be known: it names no field, or a keyed or nested one.
    Unsupported(&'static str),
}

/// The payload of a message of this definition with these values.
pub fn encode(
    definition: &'static Definition,
    values: &[FieldValue<'_>],
) -> Result<Vec<u8>, EncodeError> {
    let fields = definition.fields;
    let mut seen = std::collections::BTreeSet::new();
    if let Some(twice) = values
        .iter()
        .find(|v| !seen.insert((v.id, v.repetition, v.inner)))
    {
        return Err(EncodeError::Twice(twice.id.to_owned()));
    }
    if fields.iter().any(|f| f.kind == FieldKind::FieldIndex) {
        return encode_group(definition, values);
    }
    if let Some(inner) = definition.repeat.and_then(|r| r.inner) {
        return encode_nested(definition, inner, values);
    }
    if let Some(deeper) = values.iter().find(|v| v.inner != 0) {
        return Err(EncodeError::NoSuchField(deeper.id.to_owned()));
    }
    let (start, size) = match definition.repeat {
        Some(repeat) => {
            let start = usize::from(repeat.start_field)
                .saturating_sub(1)
                .min(fields.len());
            (start, usize::from(repeat.size).min(fields.len() - start))
        }
        None => (fields.len(), 0),
    };
    let (plain, rest) = fields.split_at(start);
    let (set, after) = rest.split_at(size);
    // The high bits of a fault code's SPN are part of the one value `spn` (SPEC-0176).
    let split_spn = definition.pgn == j1939::FAULT_CODES;
    if split_spn && values.iter().any(|v| v.id == "spnHigh") {
        return Err(EncodeError::NoSuchField("spnHigh".to_owned()));
    }

    let mut repetitions = 0;
    for value in values {
        let written = |f: &FieldInfo| {
            f.id == value.id && !matches!(f.kind, FieldKind::Reserved | FieldKind::Spare)
        };
        if set.iter().any(written) && value.repetition < MAX_REPEATS {
            repetitions = repetitions.max(value.repetition + 1);
        } else if value.repetition != 0 || !plain.iter().chain(after).any(written) {
            return Err(EncodeError::NoSuchField(value.id.to_owned()));
        }
    }

    no_gaps(set, repetitions, values)?;

    let counter = definition
        .repeat
        .and_then(|r| r.count_field)
        .and_then(|order| usize::from(order).checked_sub(1));
    let mut writer = Writer {
        bytes: Vec::new(),
        cursor: 0,
        walked: definition.is_variable(),
        over: false,
    };
    let groups = core::iter::once((plain, 0))
        .chain((0..repetitions).map(|r| (set, r)))
        .chain(core::iter::once((after, 0)));
    let width: usize = set.iter().map(|f| usize::from(f.bit_length)).sum();
    for (group, repetition) in groups {
        let in_set = core::ptr::eq(group.as_ptr(), set.as_ptr()) && !set.is_empty();
        for (at, info) in group.iter().enumerate() {
            let mut given = given_of(values, info.id, repetition);
            let part;
            if split_spn && matches!(info.id, "spn" | "spnHigh") {
                part = spn_part(info.id, given_of(values, "spn", repetition))?;
                given = part.as_ref();
            }
            if info.kind == FieldKind::DynamicValue {
                let bytes = keyed_value(group, values, repetition, given)?;
                writer.put_bytes(&bytes);
                continue;
            }
            let shift = if in_set { repetition * width } else { 0 };
            // The number of repetitions and the number of bytes follow from what they count.
            let count = if info.kind == FieldKind::DynamicLength {
                match group.iter().find(|f| f.kind == FieldKind::DynamicValue) {
                    Some(value) => {
                        let given = given_of(values, value.id, repetition);
                        let bytes = keyed_value(group, values, repetition, given)?;
                        Some(exactly(bytes.len() + between(definition, value)))
                    }
                    None => None,
                }
            } else if !in_set && counter.is_some_and(|c| fields.get(c) == Some(info)) {
                Some(exactly(repetitions))
            } else {
                group
                    .get(at + 1)
                    .filter(|next| is_counted(next))
                    .map(|next| {
                        let bytes = match given_of(values, next.id, repetition) {
                            Some(Value::Bytes(bytes)) => bytes.len(),
                            _ => 0,
                        };
                        counts_of(bytes, next.resolution)
                    })
            };
            writer.field(info, given, count, shift)?;
        }
    }
    finish(definition, writer)
}

/// Writes a definition with a set inside its repeating set (SPEC-0177) as `decode` reads it. The count
/// of each repetition is the number of its records.
fn encode_nested(
    definition: &'static Definition,
    inner: &'static Repeat,
    values: &[FieldValue<'_>],
) -> Result<Vec<u8>, EncodeError> {
    let fields = definition.fields;
    let at = |order: u8| usize::from(order).saturating_sub(1).min(fields.len());
    let outer_start = definition.repeat.map_or(0, |r| at(r.start_field));
    let (plain, set) = fields.split_at(outer_start);
    let (head, record) = set.split_at(at(inner.start_field).saturating_sub(outer_start));
    let counter = inner.count_field.and_then(|order| fields.get(at(order)));

    // For each repetition, how many records it has.
    let mut records: Vec<usize> = Vec::new();
    for value in values {
        let written = |f: &FieldInfo| {
            f.id == value.id && !matches!(f.kind, FieldKind::Reserved | FieldKind::Spare)
        };
        let deep = record.iter().any(written);
        let shallow = head.iter().any(written);
        let known = if deep {
            value.repetition < MAX_REPEATS && value.inner < MAX_REPEATS
        } else if shallow {
            value.repetition < MAX_REPEATS && value.inner == 0
        } else {
            value.repetition == 0 && value.inner == 0 && plain.iter().any(written)
        };
        if !known {
            return Err(EncodeError::NoSuchField(value.id.to_owned()));
        }
        if deep || shallow {
            records.resize(records.len().max(value.repetition + 1), 0);
        }
        if let Some(count) = records.get_mut(value.repetition).filter(|_| deep) {
            *count = (*count).max(value.inner + 1);
        }
    }
    no_gaps(set, records.len(), values)?;

    let mut writer = Writer {
        bytes: Vec::new(),
        cursor: 0,
        walked: false,
        over: false,
    };
    for info in plain {
        writer.field(info, given_of(values, info.id, 0), None, 0)?;
    }
    let width = |part: &[FieldInfo]| {
        part.iter()
            .map(|f| usize::from(f.bit_length))
            .sum::<usize>()
    };
    let (head_width, record_width) = (width(head), width(record));
    let start = head.first().map_or(0, |f| usize::from(f.bit_offset));
    let mut bit = start;
    for (repetition, &count) in records.iter().enumerate() {
        for info in head {
            let counted = (counter == Some(info)).then(|| exactly(count));
            let given = given_of(values, info.id, repetition);
            writer.field(info, given, counted, bit - start)?;
        }
        bit += head_width;
        for index in 0..count {
            let given = |id: &str| {
                values
                    .iter()
                    .find(|v| v.id == id && v.repetition == repetition && v.inner == index)
                    .map(|v| &v.value)
            };
            if !record.iter().any(|f| given(f.id).is_some()) {
                return Err(EncodeError::Gap(index));
            }
            for info in record {
                writer.field(info, given(info.id), None, bit - start - head_width)?;
            }
            bit += record_width;
        }
        if writer.over {
            break;
        }
    }
    finish(definition, writer)
}

/// What one of the two fields of an SPN holds of the whole number.
fn spn_part(id: &str, whole: Option<&Value<'_>>) -> Result<Option<Value<'static>>, EncodeError> {
    let low = (1u64 << j1939::SPN_LOW_BITS) - 1;
    let (of_low, of_high) = match whole {
        Some(Value::Code(code)) if code >> j1939::SPN_LOW_BITS <= 7 => (
            Value::Code(code & low),
            Value::Number((code >> j1939::SPN_LOW_BITS) as f64),
        ),
        None | Some(Value::Unknown) => return Ok(None),
        Some(Value::Code(_)) => return Err(EncodeError::Range("spn")),
        Some(_) => return Err(EncodeError::WrongType("spn")),
    };
    Ok(Some(if id == "spn" { of_low } else { of_high }))
}

/// Pads to the definition's length, holds the payload to what its number carries and judges it.
fn finish(definition: &'static Definition, mut writer: Writer) -> Result<Vec<u8>, EncodeError> {
    let row = lookup(definition.pgn)
        .iter()
        .find(|row| row.id == definition.id);
    let fixed = row.and_then(|row| row.length).map_or(0, usize::from);
    writer.pad(writer.bytes.len().max(fixed) * 8);
    let carried = match row.map(|row| row.transmission) {
        Some(Transmission::Single) => SINGLE_LEN,
        Some(Transmission::Fast) => MAX_PAYLOAD_LEN,
        Some(Transmission::Iso) | None => ISO_LEN,
    };
    if writer.over || writer.bytes.len() > carried {
        return Err(EncodeError::TooLong);
    }
    judge(definition, &writer.bytes)?;
    Ok(writer.bytes)
}

/// What is written is read the same way as what arrives: by this definition, and with no value that
/// a rule refuses.
fn judge(definition: &'static Definition, payload: &[u8]) -> Result<(), EncodeError> {
    let Some(mut read) = decode(definition.pgn, payload) else {
        return Err(EncodeError::OtherDefinition(definition.id));
    };
    if read.definition.id != definition.id {
        return Err(EncodeError::OtherDefinition(read.definition.id));
    }
    rules::apply(&mut read);
    let refused = read.fields.iter().find_map(|f| match f.value {
        Value::Refused(why) => Some(EncodeError::Refused(f.info.id, why)),
        _ => None,
    });
    refused.map_or(Ok(()), Err)
}

fn given_of<'v, 'a>(
    values: &'v [FieldValue<'a>],
    id: &str,
    repetition: usize,
) -> Option<&'v Value<'a>> {
    values
        .iter()
        .find(|v| v.id == id && v.repetition == repetition)
        .map(|v| &v.value)
}

/// Every repetition before the last one has a value.
fn no_gaps(
    set: &[FieldInfo],
    repetitions: usize,
    values: &[FieldValue<'_>],
) -> Result<(), EncodeError> {
    let gap = (0..repetitions).find(|at| {
        !values
            .iter()
            .any(|v| v.repetition == *at && set.iter().any(|f| f.id == v.id))
    });
    gap.map_or(Ok(()), |at| Err(EncodeError::Gap(at)))
}

fn exactly(count: usize) -> RangeInclusive<u64> {
    count as u64..=count as u64
}

/// The counts that say this many bytes, each counting `resolution` bits: the last byte may be used
/// in part.
fn counts_of(bytes: usize, resolution: f64) -> RangeInclusive<u64> {
    let most = ((bytes * 8) as f64 / resolution) as u64;
    let least = match bytes.checked_sub(1) {
        Some(whole) => ((whole * 8) as f64 / resolution) as u64 + 1,
        None => 0,
    };
    least.min(most)..=most
}

/// The bytes of a keyed value (SPEC-0149 criteria 9 and 11): as the key of its record says, and as
/// they are given when the table has no such key.
fn keyed_value(
    group: &[FieldInfo],
    values: &[FieldValue<'_>],
    repetition: usize,
    given: Option<&Value<'_>>,
) -> Result<Vec<u8>, EncodeError> {
    let key = group.iter().find(|f| f.kind == FieldKind::DynamicKey);
    let said = key.and_then(|f| Some((f.names, given_of(values, f.id, repetition)?)));
    if let (Some(key), None, Some(_)) = (key, said, given) {
        return Err(EncodeError::Missing(key.id));
    }
    let entry = match said {
        Some((Names::Keys(table), Value::Code(code))) => table
            .iter()
            .find(|(k, _)| k == code)
            .map(|(_, entry)| entry),
        _ => None,
    };
    let wrong = EncodeError::WrongType("value");
    let Some(entry) = entry else {
        return match given {
            None | Some(Value::Unknown) => Ok(Vec::new()),
            // No bytes reads back as no value, so it is said by giving none.
            Some(Value::Bytes([])) => Err(EncodeError::Range("value")),
            Some(Value::Bytes(bytes)) => Ok(bytes.to_vec()),
            Some(_) => Err(wrong),
        };
    };
    let width = usize::from(entry.bit_length.div_ceil(8));
    if entry.kind == FieldKind::IsoName {
        return match given {
            None | Some(Value::Unknown) => Ok(vec![0xFF; width]),
            Some(Value::Bytes(bytes)) if bytes.len() == width => Ok(bytes.to_vec()),
            Some(Value::Bytes(_)) => Err(EncodeError::Range("value")),
            Some(_) => Err(wrong),
        };
    }
    if entry.kind == FieldKind::StringFix {
        return match given {
            None | Some(Value::Unknown) => Ok(vec![0xFF; width]),
            Some(Value::Text(text)) if keeps(text) && text.len() <= width => {
                let mut bytes = text.as_bytes().to_vec();
                bytes.resize(width, 0xFF);
                Ok(bytes)
            }
            Some(Value::Text(_)) => Err(EncodeError::Range("value")),
            Some(_) => Err(wrong),
        };
    }
    let read = sized(entry, entry.bit_length);
    let raw = raw_of(&read, given.unwrap_or(&Value::Unknown))?;
    Ok(raw.to_le_bytes().iter().copied().take(width).collect())
}

/// Writes a group function (SPEC-0149 criteria 12 to 14) as `decode` reads it (SPEC-0093).
fn encode_group(
    definition: &'static Definition,
    values: &[FieldValue<'_>],
) -> Result<Vec<u8>, EncodeError> {
    let all = definition.fields;
    let first_set = all
        .iter()
        .position(|f| f.kind == FieldKind::FieldIndex)
        .unwrap_or(all.len());
    let (header, rest) = all.split_at(first_set);
    let selections = rest.iter().take_while(|f| f.id.starts_with("selection"));
    let (selections, parameters) = rest.split_at(selections.count());
    let code_of = |id| match given_of(values, id, 0) {
        Some(Value::Code(code)) => Some(*code),
        _ => None,
    };
    let pgn = code_of("pgn");
    let proprietary = pgn.is_some_and(is_proprietary);
    // These are there only for a proprietary number, with the reserved bits between them.
    let conditional = |at: usize, info: &FieldInfo| {
        matches!(info.id, "manufacturerCode" | "industryCode")
            || (info.kind == FieldKind::Reserved
                && at
                    .checked_sub(1)
                    .is_some_and(|before| header[before].id == "manufacturerCode"))
    };

    let mut repetitions = [0, 0];
    for value in values {
        let has = |fields: &[FieldInfo]| fields.iter().any(|f| f.id == value.id);
        let set = [selections, parameters].iter().position(|s| has(s));
        let in_header = header.iter().enumerate().any(|(at, f)| {
            f.id == value.id
                && !matches!(f.kind, FieldKind::Reserved | FieldKind::Spare)
                && (proprietary || !conditional(at, f))
        });
        match set {
            Some(set) if value.repetition < MAX_REPEATS => {
                repetitions[set] = repetitions[set].max(value.repetition + 1);
            }
            None if value.repetition == 0 && in_header => {}
            _ => return Err(EncodeError::NoSuchField(value.id.to_owned())),
        }
    }
    let sets = [(selections, repetitions[0]), (parameters, repetitions[1])];
    for (set, count) in sets {
        no_gaps(set, count, values)?;
    }

    let mut writer = Writer {
        bytes: Vec::new(),
        cursor: 0,
        walked: true,
        over: false,
    };
    for (at, info) in header.iter().enumerate() {
        if !proprietary && conditional(at, info) {
            continue;
        }
        let count = match info.id {
            "numberOfSelectionPairs" => Some(exactly(repetitions[0])),
            "numberOfParameters" => Some(exactly(repetitions[1])),
            _ => None,
        };
        writer.field(info, given_of(values, info.id, 0), count, 0)?;
    }

    // As the reader, the first one said: the header's, or a parameter's.
    let mut manufacturer = code_of("manufacturerCode");
    let mut industry = code_of("industryCode");
    for (set, count) in sets {
        let Some((number, value)) = set.split_first() else {
            continue;
        };
        for repetition in 0..count {
            // The number has a "not available" code, but a pair without it says nothing.
            let index = given_of(values, number.id, repetition);
            if matches!(index, None | Some(Value::Unknown)) {
                return Err(EncodeError::Missing(number.id));
            }
            writer.field(number, index, None, 0)?;
            let Some(value) = value.first() else {
                continue;
            };
            let at = match index {
                Some(Value::Code(number)) => usize::try_from(*number)
                    .ok()
                    .and_then(|number| number.checked_sub(1)),
                _ => None,
            };
            let named = pgn
                .zip(at)
                .and_then(|(pgn, at)| named_field(pgn, manufacturer, industry, at))
                .filter(|f| has_width(f))
                .ok_or(EncodeError::Unsupported(value.id))?;
            let given = given_of(values, value.id, repetition);
            writer.named(named, given)?;
            if let Some(Value::Code(code)) = given {
                match named.id {
                    "manufacturerCode" => manufacturer = manufacturer.or(Some(*code)),
                    "industryCode" => industry = industry.or(Some(*code)),
                    _ => {}
                }
            }
        }
    }
    let payload = finish(definition, writer)?;
    if let Some(pgn) = pgn.and_then(|pgn| u32::try_from(pgn).ok()) {
        judge_named(definition, pgn, &payload)?;
    }
    Ok(payload)
}

/// The values of a group function are held to the rules of the number they are of, which is stricter
/// than the reader is: what the app would refuse on that number it does not ask for either.
fn judge_named(
    definition: &'static Definition,
    pgn: u32,
    payload: &[u8],
) -> Result<(), EncodeError> {
    let Some(mut read) = decode(definition.pgn, payload) else {
        return Err(EncodeError::OtherDefinition(definition.id));
    };
    for field in &mut read.fields {
        if definition
            .fields
            .iter()
            .any(|own| core::ptr::eq(own, field.info))
        {
            continue;
        }
        rules::one(pgn, field);
        if let Value::Refused(why) = field.value {
            return Err(EncodeError::Refused(field.info.id, why));
        }
    }
    Ok(())
}

/// Whether a group function can say how wide the value of this field is.
fn has_width(info: &FieldInfo) -> bool {
    matches!(info.kind, FieldKind::StringLau | FieldKind::StringLz)
        || (info.bit_length > 0
            && !matches!(info.kind, FieldKind::DynamicValue | FieldKind::Variable))
}

/// Bytes whose number is in the field before.
fn is_counted(info: &FieldInfo) -> bool {
    info.kind == FieldKind::Binary && info.bit_length == 0
}

struct Writer {
    bytes: Vec<u8>,
    cursor: usize,
    /// The fields follow each other; the offsets of the table mean nothing.
    walked: bool,
    /// Something was written past what any message holds.
    over: bool,
}

impl Writer {
    /// Fills with ones up to a bit.
    fn pad(&mut self, to: usize) {
        while self.cursor < to {
            self.put(self.cursor, 1, 1);
            self.cursor += 1;
        }
        self.bytes
            .resize(self.bytes.len().max(to.div_ceil(8)), 0xFF);
    }

    fn put(&mut self, offset: usize, length: usize, raw: u64) {
        let end = offset + length;
        // Nothing grows past the longest message, whatever is asked for.
        if end > ISO_LEN * 8 {
            self.over = true;
            return;
        }
        if self.bytes.len() < end.div_ceil(8) {
            // Bits that nothing writes are ones.
            self.bytes.resize(end.div_ceil(8), 0xFF);
        }
        for bit in 0..length {
            let at = offset + bit;
            let mask = 1u8 << (at % 8);
            if let Some(byte) = self.bytes.get_mut(at / 8) {
                if (raw >> bit.min(63)) & 1 == 1 {
                    *byte |= mask;
                } else {
                    *byte &= !mask;
                }
            }
        }
    }

    fn put_bytes(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.put(self.cursor, 8, u64::from(*byte));
            self.cursor += 8;
        }
    }

    /// The value of a field of another definition, as a group function carries it: in whole bytes,
    /// and left as not available when not given, also where the definition would be told apart by it.
    fn named(&mut self, info: &FieldInfo, given: Option<&Value<'_>>) -> Result<(), EncodeError> {
        let mut info = *info;
        let said = given.is_some_and(|value| *value != Value::Unknown);
        // Who makes the equipment is asked for before the definition that says so is known.
        if !said || matches!(info.id, "manufacturerCode" | "industryCode") {
            info.match_value = None;
        }
        if said && matches!(info.kind, FieldKind::Reserved | FieldKind::Spare) {
            info.kind = FieldKind::Lookup;
        }
        self.field(&info, given, None, 0)?;
        self.pad(self.cursor.div_ceil(8) * 8);
        Ok(())
    }

    fn field(
        &mut self,
        info: &FieldInfo,
        given: Option<&Value<'_>>,
        count: Option<RangeInclusive<u64>>,
        shift: usize,
    ) -> Result<(), EncodeError> {
        let range = || EncodeError::Range(info.id);
        let wrong = || EncodeError::WrongType(info.id);
        if self.walked && matches!(info.kind, FieldKind::StringLau | FieldKind::StringLz) {
            let text = match given {
                None | Some(Value::Unknown) => "",
                Some(Value::Text(text)) => text,
                Some(_) => return Err(wrong()),
            };
            let written = string(info.kind, text).ok_or_else(range)?;
            self.put_bytes(&written);
            return Ok(());
        }
        if is_counted(info) {
            match given {
                None | Some(Value::Unknown) => {}
                Some(Value::Bytes(bytes)) => self.put_bytes(bytes),
                Some(_) => return Err(wrong()),
            }
            return Ok(());
        }
        let length = usize::from(info.bit_length);
        let offset = if self.walked {
            self.cursor
        } else {
            usize::from(info.bit_offset) + shift
        };
        self.cursor = offset + length;
        let aligned = offset % 8 == 0 && length % 8 == 0;
        match info.kind {
            FieldKind::Reserved => self.put(offset, length, u64::MAX),
            FieldKind::Spare => self.put(offset, length, 0),
            FieldKind::Binary | FieldKind::IsoName | FieldKind::StringFix if aligned => {
                let mut bytes = match (given, info.kind) {
                    (None | Some(Value::Unknown), _) => Vec::new(),
                    (Some(Value::Text(text)), FieldKind::StringFix) => {
                        if !keeps(text) || text.len() > length / 8 {
                            return Err(range());
                        }
                        text.as_bytes().to_vec()
                    }
                    (Some(Value::Bytes(bytes)), FieldKind::Binary | FieldKind::IsoName) => {
                        if bytes.len() != length / 8 {
                            return Err(range());
                        }
                        bytes.to_vec()
                    }
                    _ => return Err(wrong()),
                };
                bytes.resize(length / 8, 0xFF);
                for (at, byte) in bytes.iter().enumerate() {
                    self.put(offset + at * 8, 8, u64::from(*byte));
                }
            }
            _ => {
                let raw = match (given, info.match_value, count) {
                    // The number that tells the definition apart, said as it is in the database.
                    (Some(Value::Code(code)), Some(matched), _) if *code == matched as u64 => {
                        matched as u64
                    }
                    (Some(value), Some(matched), _) => {
                        let same = raw_of(info, value).is_ok_and(|raw| raw == matched as u64);
                        if !same {
                            return Err(EncodeError::Match(info.id));
                        }
                        matched as u64
                    }
                    (None, Some(matched), _) => matched as u64,
                    (Some(value), None, count) => {
                        let raw = raw_of(info, value)?;
                        if count.is_some_and(|n| !n.contains(&raw)) {
                            return Err(range());
                        }
                        raw
                    }
                    (None, None, Some(count)) => raw_of(info, &counted(info, *count.end()))?,
                    (None, None, None) => info
                        .unknown
                        .map(|code| code as u64)
                        .ok_or(EncodeError::Missing(info.id))?,
                };
                self.put(offset, length, raw);
            }
        }
        Ok(())
    }
}

/// A count as the value its field holds.
fn counted(info: &FieldInfo, count: u64) -> Value<'static> {
    if is_quantity(info) {
        Value::Number(count as f64 * info.resolution + info.offset)
    } else {
        Value::Code(count)
    }
}

/// Whether the field is read as a quantity and not as a code.
fn is_quantity(info: &FieldInfo) -> bool {
    matches!(
        info.kind,
        FieldKind::Number | FieldKind::Duration | FieldKind::Time | FieldKind::Date
    ) && (info.bit_length <= MAX_QUANTITY_BITS || info.resolution != 1.0)
}

/// The raw number that reads back as this value.
fn raw_of(info: &FieldInfo, value: &Value<'_>) -> Result<u64, EncodeError> {
    let range = || EncodeError::Range(info.id);
    let code = |special: Option<i64>| special.map(|c| c as u64);
    let number = match value {
        Value::Unknown => return code(info.unknown).ok_or(EncodeError::Missing(info.id)),
        Value::OutOfRange => return code(info.out_of_range).ok_or_else(range),
        Value::Reserved => return code(info.reserved).ok_or_else(range),
        Value::Number(n) if is_quantity(info) || info.kind == FieldKind::Float => {
            let factor = to_si(info.unit).map_or(1.0, |(factor, _)| factor);
            let stated = n / factor;
            let slack = info.resolution.abs() / 2.0;
            let inside = info
                .range
                .is_none_or(|(low, high)| stated >= low - slack && stated <= high + slack);
            let steps = (stated - info.offset) / info.resolution;
            if !steps.is_finite() || !inside {
                return Err(range());
            }
            if info.kind == FieldKind::Float {
                let single = steps as f32;
                return match info.bit_length {
                    32 if single.is_finite() => Ok(u64::from(single.to_bits())),
                    64 => Ok(steps.to_bits()),
                    _ => Err(range()),
                };
            }
            // Past 2^64 the conversion saturates, and the width check refuses it.
            steps.round() as i128
        }
        Value::Code(code) if !is_quantity(info) && info.kind != FieldKind::Float => {
            let number = if info.signed {
                i128::from(*code as i64)
            } else {
                i128::from(*code)
            };
            let inside = info.range.is_none_or(|(low, high)| {
                let n = number as f64 * info.resolution + info.offset;
                n >= low && n <= high
            });
            if !inside {
                return Err(range());
            }
            number
        }
        _ => return Err(EncodeError::WrongType(info.id)),
    };
    let width = u32::from(info.bit_length.min(64));
    if width == 0 {
        return Err(range());
    }
    let (low, high) = if info.signed {
        (-(1i128 << (width - 1)), (1i128 << (width - 1)) - 1)
    } else {
        (0, (1i128 << width) - 1)
    };
    let special = [info.unknown, info.out_of_range, info.reserved]
        .iter()
        .any(|c| c.is_some_and(|c| i128::from(c) == number));
    if number < low || number > high || special {
        return Err(range());
    }
    Ok(number as u64 & (u64::MAX >> (64 - width)))
}

/// Whether the reader gives the text back: it trims what a sender pads with.
fn keeps(text: &str) -> bool {
    !text.ends_with(['\0', '\u{ff}', '@'])
}

/// A string whose length is in the payload, as `string_at` reads it; `None` when it cannot be kept.
fn string(kind: FieldKind, text: &str) -> Option<Vec<u8>> {
    if !keeps(text) {
        return None;
    }
    if kind == FieldKind::StringLz {
        let length = u8::try_from(text.len()).ok()?;
        let mut out = vec![length];
        out.extend(text.as_bytes());
        out.push(0);
        return Some(out);
    }
    let (control, body) = if text.is_ascii() {
        (1, text.as_bytes().to_vec())
    } else {
        if text.ends_with('\u{ffff}') {
            return None;
        }
        (0, text.encode_utf16().flat_map(u16::to_le_bytes).collect())
    };
    let length = u8::try_from(body.len().checked_add(2)?).ok()?;
    let mut out = vec![length, control];
    out.extend(body);
    Some(out)
}

#[cfg(test)]
mod tests;
