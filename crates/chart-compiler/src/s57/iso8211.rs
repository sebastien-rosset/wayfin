//! The records and fields of an ISO/IEC 8211 file.

use super::{Damage, MAX_BYTES, Refusal};

const FIELD_END: u8 = 0x1e;
const LEADER: usize = 24;

/// One field of a record: its tag and its bytes, without the field terminator.
pub(super) struct Field<'a> {
    pub tag: &'a [u8],
    pub data: &'a [u8],
}

/// The records of a file, the data descriptive record first, each as its fields.
pub(super) fn records(bytes: &[u8]) -> Result<Vec<Vec<Field<'_>>>, Refusal> {
    if bytes.len() > MAX_BYTES {
        return Err(Refusal::TooLarge);
    }
    let mut records = Vec::new();
    let mut rest = bytes;
    while !rest.is_empty() {
        let descriptive = records.is_empty();
        let (fields, after) = record(rest, descriptive).ok_or(Refusal::Damaged {
            record: Some(records.len()),
            damage: Damage::Record,
        })?;
        records.push(fields);
        rest = after;
    }
    Ok(records)
}

/// A number written in ASCII digits.
fn number(digits: &[u8]) -> Option<usize> {
    if digits.is_empty() {
        return None;
    }
    digits.iter().try_fold(0_usize, |number, &digit| {
        let digit = char::from(digit).to_digit(10)?;
        number.checked_mul(10)?.checked_add(digit as usize)
    })
}

/// The first record of `bytes` and what follows it.
fn record(bytes: &[u8], descriptive: bool) -> Option<(Vec<Field<'_>>, &[u8])> {
    let length = number(bytes.get(..5)?)?;
    let (record, after) = bytes.split_at_checked(length)?;
    let leader = record.get(..LEADER)?;
    // The first record describes the others (L); the rest hold data (D).
    if leader[6] != if descriptive { b'L' } else { b'D' } {
        return None;
    }
    let base = number(&leader[12..17])?;
    let size_of_length = number(&leader[20..21])?;
    let size_of_position = number(&leader[21..22])?;
    let size_of_tag = number(&leader[23..24])?;
    if size_of_length == 0 || size_of_position == 0 || size_of_tag == 0 {
        return None;
    }
    let (end, directory) = record.get(LEADER..base)?.split_last()?;
    if *end != FIELD_END {
        return None;
    }
    let entry = size_of_tag + size_of_length + size_of_position;
    if directory.len() % entry != 0 {
        return None;
    }
    let area = record.get(base..)?;
    // Each byte of the field area belongs to one field, in the order of the directory, so that what
    // is read is never more than the file.
    let mut covered = 0;
    let fields = directory
        .chunks_exact(entry)
        .map(|entry| {
            let (tag, sizes) = entry.split_at(size_of_tag);
            let (length, position) = sizes.split_at(size_of_length);
            let start = number(position)?;
            if start != covered {
                return None;
            }
            covered = start.checked_add(number(length)?)?;
            let data = area.get(start..covered)?;
            // A text field at lexical level 2 ends with a two-byte terminator.
            let data = data
                .strip_suffix(&[FIELD_END])
                .or_else(|| data.strip_suffix(&[FIELD_END, 0]))?;
            Some(Field { tag, data })
        })
        .collect::<Option<Vec<_>>>()?;
    (covered == area.len()).then_some((fields, after))
}
