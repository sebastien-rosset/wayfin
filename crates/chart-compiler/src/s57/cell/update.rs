//! Update files, `.001` and on (SPEC-0186): their records change those of the base cell.

use std::collections::HashMap;

use chart::model::{Behind, Staleness};

use super::{
    Bad, DELETE, EDGE, INSERT, Identification, MODIFY, Name, Object, REVISION, Read, Records,
    Update, Vector, Warning, check_counts, check_file, field, identification, object, once, only,
    refusal, short, vector,
};
use crate::s57::iso8211::{self, Field};
use crate::s57::subfields::Subfields;
use crate::s57::{Damage, Refusal};

/// The most entries that the insertions and deletions of one cell's updates may shift along. It
/// bounds the time that a hostile file can take; NOAA's updates shift a few thousand.
const MAX_SHIFTED: usize = 1 << 26;

/// The value that removes an attribute.
const REMOVE: &str = "\u{7f}";

/// Where a list changes: the instruction, the index counting from 1 and the number of entries.
#[derive(Clone, Copy)]
struct Control {
    instruction: u8,
    index: u16,
    count: u16,
}

/// A vector record of an update.
struct VectorChange {
    vector: Vector,
    instruction: u8,
    ends: Option<Control>,
    coordinates: Option<Control>,
}

/// A feature record of an update.
struct FeatureChange {
    object: Object,
    instruction: u8,
    links: Option<Control>,
    spatial: Option<Control>,
}

/// An update file as read.
struct File {
    identification: Identification,
    vectors: Vec<VectorChange>,
    features: Vec<FeatureChange>,
}

impl File {
    fn is_empty(&self) -> bool {
        self.vectors.is_empty() && self.features.is_empty()
    }
}

/// Why the updates stop, and what to say of the file that stopped them.
struct Stop(Staleness, Option<Refusal>);

impl From<Refusal> for Stop {
    fn from(why: Refusal) -> Self {
        let staleness = if why == Refusal::Checksum {
            Staleness::Checksum
        } else {
            Staleness::Damaged
        };
        Self(staleness, Some(why))
    }
}

/// Applies `updates` to the records of a base cell, which read as `read`.
pub(super) fn apply(
    mut records: Records,
    mut read: Read,
    updates: &[Update<'_>],
) -> Result<Read, Refusal> {
    let Some(base) = records.identification.clone() else {
        return Ok(read);
    };
    // A re-issued base already holds the updates up to its own number.
    let wanted: Vec<&Update<'_>> = updates.iter().filter(|u| u.number > base.update).collect();
    let same_cell =
        |other: &Identification| (&other.name, other.agency) == (&base.name, base.agency);
    let files: Vec<Option<Result<File, Refusal>>> = wanted
        .iter()
        .map(|update| {
            update
                .bytes
                .map(|bytes| check_file(bytes, update.checksum).and_then(|()| file(bytes)))
        })
        .collect();
    // A withdrawn cell is not to be used, whatever became of the updates before the withdrawal.
    let cancels = |file: &File| {
        same_cell(&file.identification) && file.identification.edition == 0 && file.is_empty()
    };
    if files.iter().flatten().flatten().any(cancels) {
        return Err(Refusal::Cancelled);
    }
    let mut shifts = MAX_SHIFTED;
    for (update, file) in wanted.into_iter().zip(files) {
        let applied = records
            .identification
            .as_ref()
            .map_or(base.update, |i| i.update);
        let next = applied.saturating_add(1);
        let step = || -> Result<(Records, Read), Stop> {
            if update.number != next {
                return Err(Stop(Staleness::Sequence, None));
            }
            let file = file.ok_or(Stop(Staleness::Missing, None))??;
            let header = &file.identification;
            if header.update != update.number {
                return Err(Stop(Staleness::Sequence, None));
            }
            if !same_cell(header) {
                return Err(Stop(Staleness::OtherCell, None));
            }
            if header.edition != base.edition {
                let notice = Some(header.edition) == base.edition.checked_add(1) && file.is_empty();
                let why = if notice {
                    Staleness::NewEdition
                } else {
                    Staleness::OtherCell
                };
                return Err(Stop(why, None));
            }
            // A copy, so that an update is applied whole or not at all.
            let mut changed = records.clone();
            changed.change(file, &mut shifts)?;
            let read = changed.build(None)?;
            Ok((changed, read))
        };
        match step() {
            Ok(applied) => (records, read) = applied,
            Err(Stop(why, refused)) => {
                read = records.build(Some(Behind { next, why }))?;
                if let Some(why) = refused {
                    read.warnings.push(Warning::UpdateRejected {
                        update: update.number,
                        why,
                    });
                }
                break;
            }
        }
    }
    Ok(read)
}

/// Reads an update file.
fn file(bytes: &[u8]) -> Result<File, Refusal> {
    let all = iso8211::records(bytes)?;
    let mut records = all.iter().enumerate().skip(1);
    let (index, header) = records.next().ok_or(Refusal::Damaged {
        record: None,
        damage: Damage::MissingRecord,
    })?;
    let identification = header_record(index, header).map_err(|bad| refusal(Some(index), bad))?;
    let mut file = File {
        identification,
        vectors: Vec::new(),
        features: Vec::new(),
    };
    for (index, fields) in records {
        file.take(index, fields)
            .map_err(|bad| refusal(Some(index), bad))?;
    }
    let vectors: Vec<Vector> = file.vectors.iter().map(|c| c.vector.clone()).collect();
    let objects: Vec<Object> = file.features.iter().map(|c| c.object.clone()).collect();
    check_counts(&file.identification.counts, &vectors, &objects)?;
    Ok(file)
}

fn header_record(record: usize, fields: &[Field<'_>]) -> Result<Identification, Bad> {
    once(fields)?;
    only(fields, &[b"DSID", b"DSSI"])?;
    let (Some(data), Some(structure)) = (field(fields, b"DSID"), field(fields, b"DSSI")) else {
        return Err(Damage::MissingRecord.into());
    };
    identification(record, data, structure, REVISION)
}

/// The control field of a record, if it has one.
fn control(fields: &[Field<'_>], tag: &[u8]) -> Result<Option<Control>, Bad> {
    let Some(data) = field(fields, tag) else {
        return Ok(None);
    };
    let mut data = Subfields(data);
    let control = Control {
        instruction: short(data.u8())?,
        index: short(data.u16())?,
        count: short(data.u16())?,
    };
    if !matches!(control.instruction, INSERT | DELETE | MODIFY) || control.count == 0 {
        return Err(Damage::Control.into());
    }
    Ok(Some(control))
}

impl File {
    fn take(&mut self, record: usize, fields: &[Field<'_>]) -> Result<(), Bad> {
        once(fields)?;
        let update = self.identification.update;
        let levels = (
            self.identification.attribute_level,
            self.identification.national_level,
        );
        let checked = |instruction| match instruction {
            INSERT | MODIFY => Ok(()),
            // Nothing but the name goes with a deletion.
            DELETE => only(fields, &[b"VRID", b"FRID"]),
            _ => Err(Bad::from(Damage::Field)),
        };
        if let Some(data) = field(fields, b"VRID") {
            only(
                fields,
                &[
                    b"VRID", b"ATTV", b"VRPC", b"VRPT", b"SGCC", b"SG2D", b"SG3D",
                ],
            )?;
            let (mut vector, instruction) = vector(record, data, fields)?;
            checked(instruction)?;
            vector.update = update;
            self.vectors.push(VectorChange {
                vector,
                instruction,
                ends: control(fields, b"VRPC")?,
                coordinates: control(fields, b"SGCC")?,
            });
        } else if let Some(data) = field(fields, b"FRID") {
            only(
                fields,
                &[
                    b"FRID", b"FOID", b"ATTF", b"NATF", b"FFPC", b"FFPT", b"FSPC", b"FSPT",
                ],
            )?;
            let (mut object, instruction) = object(record, data, fields, levels)?;
            checked(instruction)?;
            object.update = update;
            self.features.push(FeatureChange {
                object,
                instruction,
                links: control(fields, b"FFPC")?,
                spatial: control(fields, b"FSPC")?,
            });
        } else {
            return Err(Damage::Field.into());
        }
        Ok(())
    }
}

/// Changes a list as its control field says. `new` are the entries the update record holds.
fn splice<T>(
    list: &mut Vec<T>,
    control: Option<Control>,
    new: Vec<T>,
    shifts: &mut usize,
) -> Result<(), Damage> {
    let Some(control) = control else {
        // Entries with nothing to say where they go.
        return if new.is_empty() {
            Ok(())
        } else {
            Err(Damage::Control)
        };
    };
    let count = usize::from(control.count);
    let (removed, added) = match control.instruction {
        INSERT => (0, count),
        DELETE => (count, 0),
        _ => (count, count),
    };
    let start = usize::from(control.index)
        .checked_sub(1)
        .ok_or(Damage::Control)?;
    let end = start + removed;
    if new.len() != added || end > list.len() || start > list.len() {
        return Err(Damage::Control);
    }
    if removed != added {
        *shifts = shifts
            .checked_sub(list.len() - end)
            .ok_or(Damage::Control)?;
    }
    list.splice(start..end, new);
    Ok(())
}

/// Adds, replaces and removes attributes.
fn merge(into: &mut Vec<(u16, String)>, from: Vec<(u16, String)>) -> Result<(), Damage> {
    let mut seen = std::collections::HashSet::new();
    for (code, text) in from {
        // Two values for one attribute: neither can be trusted.
        if !seen.insert(code) {
            return Err(Damage::Field);
        }
        if text == REMOVE {
            into.retain(|(held, _)| *held != code);
        } else if let Some(held) = into.iter_mut().find(|(held, _)| *held == code) {
            held.1 = text;
        } else {
            into.push((code, text));
        }
    }
    Ok(())
}

impl Vector {
    fn modify(&mut self, change: VectorChange, shifts: &mut usize) -> Result<(), Damage> {
        let new = change.vector;
        merge(&mut self.attributes, new.attributes)?;
        splice(&mut self.ends, change.ends, new.ends, shifts)?;
        let soundings = !self.soundings.is_empty() || !new.soundings.is_empty();
        if soundings && !new.points.is_empty() {
            return Err(Damage::Field);
        }
        if soundings {
            splice(
                &mut self.soundings,
                change.coordinates,
                new.soundings,
                shifts,
            )?;
        } else if change.coordinates.is_none() && self.name.0 == EDGE && self.points.is_empty() {
            // The standard's one exception: a straight edge takes its points as they are.
            self.points = new.points;
        } else {
            splice(&mut self.points, change.coordinates, new.points, shifts)?;
        }
        (self.update, self.record, self.version) = (new.update, new.record, new.version);
        Ok(())
    }
}

impl Object {
    fn modify(&mut self, change: FeatureChange, shifts: &mut usize) -> Result<(), Damage> {
        let new = change.object;
        if (new.class, new.primitive, new.id) != (self.class, self.primitive, self.id) {
            return Err(Damage::Field);
        }
        merge(&mut self.attributes, new.attributes)?;
        merge(&mut self.national, new.national)?;
        splice(&mut self.links, change.links, new.links, shifts)?;
        splice(&mut self.spatial, change.spatial, new.spatial, shifts)?;
        (self.update, self.record, self.version) = (new.update, new.record, new.version);
        Ok(())
    }
}

/// What a record of an update does to the one it names.
fn follows(instruction: u8, held: Option<u16>, version: u16) -> Result<(), Damage> {
    match (instruction, held) {
        (INSERT, Some(_)) => Err(Damage::DuplicateName),
        (INSERT, None) if version == 1 => Ok(()),
        (INSERT, None) => Err(Damage::Version),
        (_, None) => Err(Damage::Target),
        (_, Some(held)) if held.checked_add(1) == Some(version) => Ok(()),
        _ => Err(Damage::Version),
    }
}

/// Records with their deletions marked, found by name.
struct Named<K, T> {
    records: Vec<Option<T>>,
    places: HashMap<K, usize>,
}

impl<K: std::hash::Hash + Eq, T> Named<K, T> {
    fn new(records: Vec<T>, key: impl Fn(&T) -> K) -> Self {
        let places = records
            .iter()
            .enumerate()
            .map(|(place, record)| (key(record), place))
            .collect();
        Self {
            records: records.into_iter().map(Some).collect(),
            places,
        }
    }

    fn get(&mut self, key: &K) -> Option<&mut T> {
        let place = *self.places.get(key)?;
        self.records.get_mut(place)?.as_mut()
    }

    fn insert(&mut self, key: K, record: T) {
        self.places.insert(key, self.records.len());
        self.records.push(Some(record));
    }

    fn delete(&mut self, key: &K) {
        if let Some(place) = self.places.remove(key)
            && let Some(record) = self.records.get_mut(place)
        {
            *record = None;
        }
    }

    fn into_records(self) -> Vec<T> {
        self.records.into_iter().flatten().collect()
    }
}

impl Records {
    /// Changes the records as the file says, in its order.
    fn change(&mut self, file: File, shifts: &mut usize) -> Result<(), Refusal> {
        let at = |record, damage| Refusal::Damaged {
            record: Some(record),
            damage,
        };
        let mut vectors: Named<Name, Vector> =
            Named::new(std::mem::take(&mut self.vectors), |v| v.name);
        for change in file.vectors {
            let (key, record) = (change.vector.name, change.vector.record);
            let held = vectors.get(&key).map(|v| v.version);
            follows(change.instruction, held, change.vector.version).map_err(|d| at(record, d))?;
            match change.instruction {
                INSERT => vectors.insert(key, change.vector),
                DELETE => vectors.delete(&key),
                _ => {
                    if let Some(vector) = vectors.get(&key) {
                        vector.modify(change, shifts).map_err(|d| at(record, d))?;
                    }
                }
            }
        }
        self.vectors = vectors.into_records();
        let mut objects: Named<u32, Object> =
            Named::new(std::mem::take(&mut self.objects), |o| o.number);
        for change in file.features {
            let (key, record) = (change.object.number, change.object.record);
            let held = objects.get(&key).map(|o| o.version);
            follows(change.instruction, held, change.object.version).map_err(|d| at(record, d))?;
            match change.instruction {
                INSERT => objects.insert(key, change.object),
                DELETE => objects.delete(&key),
                _ => {
                    if let Some(object) = objects.get(&key) {
                        object.modify(change, shifts).map_err(|d| at(record, d))?;
                    }
                }
            }
        }
        self.objects = objects.into_records();
        if let Some(held) = &mut self.identification {
            (held.update, held.issued) = (file.identification.update, file.identification.issued);
        }
        Ok(())
    }
}
