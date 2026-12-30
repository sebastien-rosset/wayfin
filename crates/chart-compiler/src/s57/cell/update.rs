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

/// The most entries of long lists that one cell's updates may make the reader go over again: those
/// that insertions and deletions shift along, and the attributes held when more are merged in. It
/// bounds the time that a hostile file can take; NOAA's updates need a few thousand.
const MAX_REWORKED: usize = 1 << 25;

/// How much dearer it is to index an attribute for a merge than to shift an entry along.
const INDEXING: usize = 8;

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

/// What a file says it is, which is read also when it cannot be applied.
pub(crate) struct Identity {
    pub(crate) agency: u16,
    /// 0 cancels the cell.
    pub(crate) edition: u32,
    pub(crate) issued: (u16, u8, u8),
}

/// What an update file says it is for: the cell's name, its agency and the edition, 0 for a
/// cancellation. Nothing of a file that cannot be read.
pub(crate) fn identity(bytes: &[u8], checksum: Option<u32>) -> Option<Identity> {
    check_file(bytes, checksum).ok()?;
    let identification = file(bytes).ok()?.identification;
    Some(Identity {
        agency: identification.agency,
        edition: identification.edition,
        issued: identification.issued,
    })
}

/// The day a base or an update file says it was issued, read from its identification alone.
pub(crate) fn issued(bytes: &[u8]) -> Option<(u16, u8, u8)> {
    let all = iso8211::records(bytes).ok()?;
    // The first record describes the fields, and names DSID too.
    let fields = all
        .iter()
        .skip(1)
        .find(|fields| field(fields, b"DSID").is_some())?;
    let data = field(fields, b"DSID")?;
    let structure = field(fields, b"DSSI")?;
    // A base file says 1 of its purpose and an update 2.
    [1, REVISION]
        .into_iter()
        .find_map(|purpose| identification(1, data, structure, purpose).ok())
        .map(|found| found.issued)
}

/// Applies `updates` to the records of a base cell, which read as `read`.
pub(super) fn apply(records: Records, read: Read, updates: &[Update<'_>]) -> Result<Read, Refusal> {
    let Some(base) = records.identification.clone() else {
        return Ok(read);
    };
    let (files, stop) = files(&base, updates)?;
    if files.is_empty() && stop.is_none() {
        return Ok(read);
    }
    let (mut state, failed) = changed(&records, &files);
    let mut stop = failed.or(stop);
    let behind = |stop: &Option<(u32, Stop)>| {
        stop.as_ref()
            .map(|&(next, Stop(why, _))| Behind { next, why })
    };
    // The cell is built once, when all that can be applied has been. Only when that fails is it
    // built after each update, to find the one to stop before.
    let mut read = match state.build(behind(&stop)) {
        Ok(read) => read,
        Err(_) => {
            let (good, failed) = first_unreadable(&records, &files);
            state = changed(&records, &files[..good]).0;
            stop = failed;
            state.build(behind(&stop))?
        }
    };
    if let Some((update, Stop(_, Some(why)))) = stop {
        read.warnings.push(Warning::UpdateRejected { update, why });
    }
    Ok(read)
}

/// The update files that follow one another from the base, and why they end if they do not reach
/// the last one given. The number is that of the update they end before.
#[allow(clippy::type_complexity)]
fn files(
    base: &Identification,
    updates: &[Update<'_>],
) -> Result<(Vec<File>, Option<(u32, Stop)>), Refusal> {
    // A re-issued base already holds the updates up to its own number.
    let wanted: Vec<&Update<'_>> = updates.iter().filter(|u| u.number > base.update).collect();
    let same_cell =
        |other: &Identification| (&other.name, other.agency) == (&base.name, base.agency);
    let read: Vec<Option<Result<File, Refusal>>> = wanted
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
    if read.iter().flatten().flatten().any(cancels) {
        return Err(Refusal::Cancelled);
    }
    let mut files = Vec::new();
    let mut next = base.update.saturating_add(1);
    for (update, file) in wanted.into_iter().zip(read) {
        let follows = || -> Result<File, Stop> {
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
            Ok(file)
        };
        match follows() {
            Ok(file) => files.push(file),
            Err(stop) => return Ok((files, Some((next, stop)))),
        }
        next = next.saturating_add(1);
    }
    Ok((files, None))
}

/// The records after `files`, or after those before the first whose records do not follow from the
/// ones held, which is then why.
fn changed(base: &Records, files: &[File]) -> (Records, Option<(u32, Stop)>) {
    let mut records = base.clone();
    let mut rework = MAX_REWORKED;
    for (good, file) in files.iter().enumerate() {
        if let Err(why) = records.change(file, &mut rework) {
            // The file that failed is half applied: start again without it.
            let records = changed(base, &files[..good]).0;
            return (records, Some((file.identification.update, why.into())));
        }
    }
    (records, None)
}

/// How many of `files` leave a cell that can be read, one after another, and why the next does not.
fn first_unreadable(base: &Records, files: &[File]) -> (usize, Option<(u32, Stop)>) {
    let mut records = base.clone();
    let mut rework = MAX_REWORKED;
    for (good, file) in files.iter().enumerate() {
        let read = records
            .change(file, &mut rework)
            .and_then(|()| records.build(None));
        if let Err(why) = read {
            return (good, Some((file.identification.update, why.into())));
        }
    }
    (files.len(), None)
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
    rework: &mut usize,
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
        *rework = rework
            .checked_sub(list.len() - end)
            .ok_or(Damage::Control)?;
    }
    list.splice(start..end, new);
    Ok(())
}

/// Adds, replaces and removes attributes.
fn merge(
    into: &mut Vec<(u16, String)>,
    from: &[(u16, String)],
    rework: &mut usize,
) -> Result<(), Damage> {
    if from.is_empty() {
        return Ok(());
    }
    *rework = rework
        .checked_sub(into.len().saturating_mul(INDEXING))
        .ok_or(Damage::Control)?;
    // Where each attribute held is, so that a long record is not searched once for each new one.
    let mut held: HashMap<u16, usize> = into
        .iter()
        .enumerate()
        .map(|(place, &(code, _))| (code, place))
        .collect();
    let mut removed = vec![false; into.len()];
    let mut seen = std::collections::HashSet::new();
    for (code, text) in from {
        // Two values for one attribute: neither can be trusted.
        if !seen.insert(*code) {
            return Err(Damage::Field);
        }
        match held.get(code) {
            Some(&place) if text == REMOVE => removed[place] = true,
            Some(&place) => into[place].1.clone_from(text),
            None if text == REMOVE => {}
            None => {
                held.insert(*code, into.len());
                into.push((*code, text.clone()));
                removed.push(false);
            }
        }
    }
    let mut gone = removed.iter();
    into.retain(|_| !gone.next().copied().unwrap_or(false));
    Ok(())
}

impl Vector {
    fn modify(&mut self, change: &VectorChange, rework: &mut usize) -> Result<(), Damage> {
        let new = &change.vector;
        merge(&mut self.attributes, &new.attributes, rework)?;
        splice(&mut self.ends, change.ends, new.ends.clone(), rework)?;
        let soundings = !self.soundings.is_empty() || !new.soundings.is_empty();
        if soundings && !new.points.is_empty() {
            return Err(Damage::Field);
        }
        if soundings {
            splice(
                &mut self.soundings,
                change.coordinates,
                new.soundings.clone(),
                rework,
            )?;
        } else if change.coordinates.is_none() && self.name.0 == EDGE && self.points.is_empty() {
            // The standard's one exception: a straight edge takes its points as they are.
            self.points.clone_from(&new.points);
        } else {
            splice(
                &mut self.points,
                change.coordinates,
                new.points.clone(),
                rework,
            )?;
        }
        // As in a base file: soundings are positions of their own, and never an edge's.
        if !self.soundings.is_empty() && (self.name.0 == EDGE || !self.points.is_empty()) {
            return Err(Damage::Field);
        }
        (self.update, self.record, self.version) = (new.update, new.record, new.version);
        Ok(())
    }
}

impl Object {
    fn modify(&mut self, change: &FeatureChange, rework: &mut usize) -> Result<(), Damage> {
        let new = &change.object;
        if (new.class, new.primitive, new.id) != (self.class, self.primitive, self.id) {
            return Err(Damage::Field);
        }
        merge(&mut self.attributes, &new.attributes, rework)?;
        merge(&mut self.national, &new.national, rework)?;
        splice(&mut self.links, change.links, new.links.clone(), rework)?;
        splice(
            &mut self.spatial,
            change.spatial,
            new.spatial.clone(),
            rework,
        )?;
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
    fn change(&mut self, file: &File, rework: &mut usize) -> Result<(), Refusal> {
        let at = |record, damage| Refusal::Damaged {
            record: Some(record),
            damage,
        };
        let mut vectors: Named<Name, Vector> =
            Named::new(std::mem::take(&mut self.vectors), |v| v.name);
        for change in &file.vectors {
            let (key, record) = (change.vector.name, change.vector.record);
            let held = vectors.get(&key).map(|v| v.version);
            follows(change.instruction, held, change.vector.version).map_err(|d| at(record, d))?;
            match change.instruction {
                INSERT => vectors.insert(key, change.vector.clone()),
                DELETE => vectors.delete(&key),
                _ => {
                    if let Some(vector) = vectors.get(&key) {
                        vector.modify(change, rework).map_err(|d| at(record, d))?;
                    }
                }
            }
        }
        self.vectors = vectors.into_records();
        let mut objects: Named<u32, Object> =
            Named::new(std::mem::take(&mut self.objects), |o| o.number);
        for change in &file.features {
            let (key, record) = (change.object.number, change.object.record);
            let held = objects.get(&key).map(|o| o.version);
            follows(change.instruction, held, change.object.version).map_err(|d| at(record, d))?;
            match change.instruction {
                INSERT => objects.insert(key, change.object.clone()),
                DELETE => objects.delete(&key),
                _ => {
                    if let Some(object) = objects.get(&key) {
                        object.modify(change, rework).map_err(|d| at(record, d))?;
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
