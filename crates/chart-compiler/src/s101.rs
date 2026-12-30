//! Reading S-101 base cells (SPEC-0201), as ISO/IEC 8211 (S-100 Part 10a). The operation takes
//! bytes and does no I/O.
//!
//! The file is read in two passes. The first reads every record; the second turns the names that
//! records call each other by into the indexes of the model.

mod codes;
mod features;
mod records;
mod spatial;
mod update;

pub(crate) use update::identity;

#[cfg(test)]
pub(crate) mod tests;

use chart::model::{Behind, Cell, Fault, Header, Value};

use crate::s57::crc::crc32;
use crate::s57::iso8211;
use crate::s57::{Damage, MAX_BYTES, Read, Refusal, Unsupported, Update, Warning};
use records::Records;

/// The most curve uses that composite curves and features may expand to.
const MAX_USES: usize = 4_000_000;

/// Why one record cannot be taken.
#[derive(Debug)]
enum Bad {
    Damaged(Damage),
    Unsupported(Unsupported),
    /// It expands to more than [`MAX_USES`].
    TooLarge,
}

impl From<Damage> for Bad {
    fn from(damage: Damage) -> Self {
        Self::Damaged(damage)
    }
}

impl From<Unsupported> for Bad {
    fn from(why: Unsupported) -> Self {
        Self::Unsupported(why)
    }
}

/// A field that ends early.
fn short<T>(read: Option<T>) -> Result<T, Bad> {
    read.ok_or(Bad::Damaged(Damage::Field))
}

fn refusal(record: Option<usize>, bad: Bad) -> Refusal {
    match bad {
        Bad::Damaged(damage) => Refusal::Damaged { record, damage },
        Bad::Unsupported(why) => Refusal::Unsupported(why),
        Bad::TooLarge => Refusal::TooLarge,
    }
}

/// What is checked of a file before any of it is read.
fn check_file(bytes: &[u8], checksum: Option<u32>) -> Result<(), Refusal> {
    if bytes.len() > MAX_BYTES {
        return Err(Refusal::TooLarge);
    }
    if checksum.is_some_and(|expected| expected != crc32(bytes)) {
        return Err(Refusal::Checksum);
    }
    Ok(())
}

/// Reads a base cell and applies its updates, in order (SPEC-0207). `checksum` is the
/// catalogue's, if there is one.
///
/// # Errors
///
/// The cell is refused.
pub fn read_cell(
    bytes: &[u8],
    checksum: Option<u32>,
    updates: &[Update<'_>],
) -> Result<Read, Refusal> {
    check_file(bytes, checksum)?;
    let mut records = Records::default();
    for (index, fields) in iso8211::records(bytes)?.iter().enumerate().skip(1) {
        records
            .take(index, fields)
            .map_err(|bad| refusal(Some(index), bad))?;
    }
    // The counts are of the base file, so they are checked before any update changes it.
    if let Some(general) = &records.general {
        records.counted = records.check_counts(general)?;
    }
    let read = build(&records, None)?;
    update::apply(records, read, updates)
}

fn build(records: &Records, behind: Option<Behind>) -> Result<Read, Refusal> {
    let missing = Refusal::Damaged {
        record: None,
        damage: Damage::MissingRecord,
    };
    let (Some(general), Some(datum)) = (&records.general, &records.datum) else {
        return Err(missing);
    };
    let mut warnings = Vec::new();
    if general.edition.is_none() || !records.counted {
        warnings.push(Warning::UnreadableHeader {
            record: general.record,
        });
    }
    let sounding_datum = match datum.sounding {
        None => Value::Absent,
        Some(Some(code @ 1..=30)) => Value::Given(code),
        Some(_) => {
            warnings.push(Warning::UnreadableHeader {
                record: datum.record,
            });
            Value::Unknown
        }
    };
    let mut spatial = spatial::Spatial::new(records, general, &mut warnings)?;
    let built = features::build(records, &mut spatial, &mut warnings)?;
    let (edition, update) = general.edition.unwrap_or_default();
    let header = Header {
        name: general.name.clone(),
        agency: 0,
        edition,
        update,
        issued: general.issued,
        behind,
        usage: Value::Absent,
        scale: built.scale.map_or(Value::Absent, Value::Given),
        vertical_datum: Value::Absent,
        sounding_datum,
        signing: Default::default(),
    };
    let cell = Cell::new(
        header,
        spatial.nodes,
        spatial.edges,
        spatial.sounding_groups,
        built.features,
    )
    .map_err(|bad| Refusal::Damaged {
        record: bad
            .feature
            .and_then(|i| records.features.get(i))
            .map(|f| f.record),
        damage: match bad.fault {
            Fault::Missing => Damage::Pointer,
            Fault::Open => Damage::Ring,
            Fault::Repeated => Damage::Repeated,
        },
    })?;
    Ok(Read { cell, warnings })
}
