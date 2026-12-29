//! Update files, `.001` and on (SPEC-0207): their records change those of the base cell. What
//! stops the updates, and what becomes of the cell then, is as for S-57 (SPEC-0186).

use std::collections::{HashMap, HashSet};

use chart::model::{Behind, Staleness};

use super::records::{
    self, COMPOSITE, CURVE, Composite, Datum, FEATURE, General, INFORMATION, INSERT, MULTI_POINT,
    Name, Node, POINT, Records, SURFACE, find,
};
use super::{Bad, build, check_file, refusal, short};
use crate::s57::iso8211::{self, Field};
use crate::s57::subfields::Subfields;
use crate::s57::{Damage, Identity, Read, Refusal, Update, Warning};

const DELETE: u8 = 2;
const MODIFY: u8 = 3;

/// The most entries of long lists that one cell's updates may make the reader go over again. It
/// bounds the time that a hostile file can take.
const MAX_REWORKED: usize = 1 << 25;

/// One record of an update file.
struct Change<'a> {
    record: usize,
    /// The tag of its identifier field.
    tag: &'static [u8],
    name: Name,
    /// The number of its class in the file's table, of an information or feature record.
    class: Option<u16>,
    version: u16,
    instruction: u8,
    fields: Vec<Field<'a>>,
}

/// An update file as read.
struct File<'a> {
    general: General,
    datum: Option<Datum>,
    changes: Vec<Change<'a>>,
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

/// The edition and update number that a file states.
fn stated(general: &General) -> (u32, u32) {
    general.edition.unwrap_or_default()
}

/// What an update file says it is for: its edition, 0 for a cancellation, and day of issue.
/// Nothing of a file that cannot be read, is of another cell than `name`, or cancels and changes
/// records at once.
pub(crate) fn identity(bytes: &[u8], checksum: Option<u32>, name: &str) -> Option<Identity> {
    check_file(bytes, checksum).ok()?;
    let File {
        general, changes, ..
    } = file(bytes).ok()?;
    let cancels = general.edition.is_some_and(|(edition, _)| edition == 0);
    if general.name != name || (cancels && !changes.is_empty()) {
        return None;
    }
    Some(Identity {
        // S-101 gives a dataset no agency number.
        agency: 0,
        edition: general.edition?.0,
        issued: general.issued,
    })
}

/// Applies `updates` to the records of a base cell, which read as `read`.
pub(super) fn apply(records: Records, read: Read, updates: &[Update<'_>]) -> Result<Read, Refusal> {
    let Some(base) = records.general.clone() else {
        return Ok(read);
    };
    let (files, stop) = files(&base, records.datum.as_ref(), updates)?;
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
    let mut read = match build(&state, behind(&stop)) {
        Ok(read) => read,
        Err(_) => {
            let (good, failed) = first_unreadable(&records, &files);
            state = changed(&records, &files[..good]).0;
            stop = failed;
            build(&state, behind(&stop))?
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
fn files<'a>(
    base: &General,
    datum: Option<&Datum>,
    updates: &[Update<'a>],
) -> Result<(Vec<File<'a>>, Option<(u32, Stop)>), Refusal> {
    let (edition, held) = stated(base);
    // A re-issued base already holds the updates up to its own number.
    let wanted: Vec<&Update<'a>> = updates.iter().filter(|u| u.number > held).collect();
    let read: Vec<Option<Result<File<'a>, Refusal>>> = wanted
        .iter()
        .map(|update| {
            update
                .bytes
                .map(|bytes| check_file(bytes, update.checksum).and_then(|()| file(bytes)))
        })
        .collect();
    // A withdrawn cell is not to be used, whatever became of the updates before the withdrawal.
    let cancels = |file: &File<'_>| {
        file.general.name == base.name
            && file
                .general
                .edition
                .is_some_and(|(edition, _)| edition == 0)
            && file.changes.is_empty()
    };
    if read.iter().flatten().flatten().any(cancels) {
        return Err(Refusal::Cancelled);
    }
    let mut files = Vec::new();
    let mut next = held.saturating_add(1);
    for (update, file) in wanted.into_iter().zip(read) {
        let follows = || -> Result<File<'a>, Stop> {
            if update.number != next {
                return Err(Stop(Staleness::Sequence, None));
            }
            let file = file.ok_or(Stop(Staleness::Missing, None))??;
            let (theirs, number) = stated(&file.general);
            if number != update.number {
                return Err(Stop(Staleness::Sequence, None));
            }
            if file.general.name != base.name {
                return Err(Stop(Staleness::OtherCell, None));
            }
            if theirs != edition {
                let notice = Some(theirs) == edition.checked_add(1) && file.changes.is_empty();
                let why = if notice {
                    Staleness::NewEdition
                } else {
                    Staleness::OtherCell
                };
                return Err(Stop(why, None));
            }
            // Positions are read with one factor and origin for the whole cell.
            let scaled = |g: &General| (g.factor.map(f64::to_bits), g.origin.map(f64::to_bits));
            if scaled(&file.general) != scaled(base) {
                return Err(Refusal::Damaged {
                    record: Some(file.general.record),
                    damage: Damage::Factor,
                }
                .into());
            }
            // Every sounding of the cell is from one datum.
            let sounding = |datum: Option<&Datum>| datum.and_then(|d| d.sounding);
            if let Some(theirs) = &file.datum
                && sounding(Some(theirs)) != sounding(datum)
            {
                return Err(Refusal::Damaged {
                    record: Some(theirs.record),
                    damage: Damage::Field,
                }
                .into());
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
fn changed(base: &Records, files: &[File<'_>]) -> (Records, Option<(u32, Stop)>) {
    let mut records = base.clone();
    let mut rework = MAX_REWORKED;
    for (good, file) in files.iter().enumerate() {
        if let Err(why) = change(&mut records, file, &mut rework) {
            // The file that failed is half applied: start again without it.
            let records = changed(base, &files[..good]).0;
            return (records, Some((stated(&file.general).1, why.into())));
        }
    }
    (records, None)
}

/// How many of `files` leave a cell that can be read, one after another, and why the next does not.
fn first_unreadable(base: &Records, files: &[File<'_>]) -> (usize, Option<(u32, Stop)>) {
    let mut records = base.clone();
    let mut rework = MAX_REWORKED;
    for (good, file) in files.iter().enumerate() {
        let read = change(&mut records, file, &mut rework).and_then(|()| build(&records, None));
        if let Err(why) = read {
            return (good, Some((stated(&file.general).1, why.into())));
        }
    }
    (files.len(), None)
}

/// The identifier fields, the kind of record each names and its place in the header's counts.
const KINDS: [(&[u8], u8, usize); 7] = [
    (b"IRID", INFORMATION, 0),
    (b"PRID", POINT, 1),
    (b"MRID", MULTI_POINT, 2),
    (b"CRID", CURVE, 3),
    (b"CCID", COMPOSITE, 4),
    (b"SRID", SURFACE, 5),
    (b"FRID", FEATURE, 6),
];

/// Reads an update file.
fn file(bytes: &[u8]) -> Result<File<'_>, Refusal> {
    let mut all = iso8211::records(bytes)?.into_iter().enumerate().skip(1);
    let missing = Refusal::Damaged {
        record: None,
        damage: Damage::MissingRecord,
    };
    let (index, header) = all.next().ok_or(missing)?;
    let general = records::general(index, &header).map_err(|bad| refusal(Some(index), bad))?;
    let mut file = File {
        general,
        datum: None,
        changes: Vec::new(),
    };
    let mut counts = [0_u64; 7];
    for (record, fields) in all {
        let at = |bad| refusal(Some(record), bad);
        if find(&fields, b"CSID").is_some() {
            let datum = records::datum(record, &fields).map_err(at)?;
            if file.datum.replace(datum).is_some() {
                return Err(at(Damage::Field.into()));
            }
            continue;
        }
        let (tag, kind, counted, data) = KINDS
            .iter()
            .find_map(|&(tag, kind, counted)| Some((tag, kind, counted, find(&fields, tag)?)))
            .ok_or_else(|| at(Damage::Field.into()))?;
        let classed = matches!(kind, INFORMATION | FEATURE);
        let (name, class, version, instruction) = records::head(data, classed).map_err(at)?;
        if name.0 != kind || !matches!(instruction, INSERT | DELETE | MODIFY) {
            return Err(at(Damage::Field.into()));
        }
        counts[counted] += 1;
        file.changes.push(Change {
            record,
            tag,
            name,
            class,
            version,
            instruction,
            fields,
        });
    }
    // Fewer than declared is a loss, as of a base file.
    let declared = file.general.counts.iter().map(|&n| u64::from(n));
    if declared.zip(counts).any(|(declared, held)| held < declared) {
        return Err(Refusal::Damaged {
            record: None,
            damage: Damage::Counts,
        });
    }
    Ok(file)
}

/// Takes the cost from what is left.
fn spend(rework: &mut usize, cost: usize) -> Result<(), Bad> {
    *rework = rework.checked_sub(cost).ok_or(Bad::TooLarge)?;
    Ok(())
}

/// Where each record of each name is in its list.
fn places(records: &Records) -> HashMap<Name, usize> {
    fn of<T>(list: &[T], kind: u8, id: fn(&T) -> u32) -> impl Iterator<Item = (Name, usize)> {
        list.iter()
            .enumerate()
            .map(move |(at, record)| ((kind, id(record)), at))
    }
    of(&records.points, POINT, |r| r.id)
        .chain(of(&records.multi_points, MULTI_POINT, |r| r.id))
        .chain(of(&records.curves, CURVE, |r| r.id))
        .chain(of(&records.composites, COMPOSITE, |r| r.id))
        .chain(of(&records.surfaces, SURFACE, |r| r.id))
        .chain(of(&records.features, FEATURE, |r| r.id))
        .collect()
}

/// Applies one file.
fn change(records: &mut Records, file: &File<'_>, rework: &mut usize) -> Result<(), Refusal> {
    let mut places = places(records);
    let mut gone: HashSet<Name> = HashSet::new();
    let number = stated(&file.general).1;
    let mut composites = false;
    for change in &file.changes {
        let at = |bad| refusal(Some(change.record), bad);
        composites |= change.name.0 == COMPOSITE;
        if change.instruction == INSERT {
            if change.version != 1 {
                return Err(at(Damage::Version.into()));
            }
            // A name deleted earlier in this file is free once its record is taken out.
            if records.versions.contains_key(&change.name) {
                return Err(at(Damage::DuplicateName.into()));
            }
            if gone.contains(&change.name) {
                return Err(at(Damage::DuplicateName.into()));
            }
            records
                .add(&file.general, change.record, &change.fields)
                .map_err(at)?;
            let place = written(records, change.name.0, number);
            places.insert(change.name, place);
            continue;
        }
        let Some(&held) = records.versions.get(&change.name) else {
            return Err(at(Damage::Target.into()));
        };
        if held.checked_add(1) != Some(change.version) {
            return Err(at(Damage::Version.into()));
        }
        if change.instruction == DELETE {
            // Nothing but the name goes with a deletion.
            let bare = |f: &Field<'_>| f.tag == b"0001" || f.tag == change.tag;
            if !change.fields.iter().all(bare) {
                return Err(at(Damage::Field.into()));
            }
            records.versions.remove(&change.name);
            gone.insert(change.name);
        } else {
            modify(records, &places, &file.general, change, number, rework).map_err(at)?;
            records.versions.insert(change.name, change.version);
        }
    }
    if !gone.is_empty() {
        records.remove(&gone);
    }
    if composites {
        records.composites = ordered(std::mem::take(&mut records.composites));
    }
    if let Some(general) = &mut records.general {
        general.edition = file.general.edition;
        general.issued = file.general.issued;
    }
    Ok(())
}

/// Notes the update that wrote the record just added, and gives its place.
fn written(records: &mut Records, kind: u8, number: u32) -> usize {
    macro_rules! last {
        ($list:expr) => {{
            if let Some(record) = $list.last_mut() {
                record.update = number;
            }
            $list.len().saturating_sub(1)
        }};
    }
    match kind {
        POINT => last!(records.points),
        MULTI_POINT => last!(records.multi_points),
        CURVE => last!(records.curves),
        COMPOSITE => last!(records.composites),
        SURFACE => last!(records.surfaces),
        FEATURE => last!(records.features),
        _ => 0,
    }
}

/// The composite curves with each after those it is made of, as the cell is built from them. An
/// update may make an old one use a new one. Those that use each other stay as they are, and the
/// cell is then not sound.
fn ordered(composites: Vec<Composite>) -> Vec<Composite> {
    let places: HashMap<u32, usize> = composites
        .iter()
        .enumerate()
        .map(|(at, c)| (c.id, at))
        .collect();
    let mut order = Vec::with_capacity(composites.len());
    let mut seen = vec![false; composites.len()];
    for first in 0..composites.len() {
        // Each with the next of its parts to look at.
        let mut stack = vec![(first, 0)];
        if std::mem::replace(&mut seen[first], true) {
            continue;
        }
        while let Some((at, part)) = stack.pop() {
            let Some(used) = composites[at].parts.get(part) else {
                order.push(at);
                continue;
            };
            stack.push((at, part + 1));
            if used.name.0 == COMPOSITE
                && let Some(&inner) = places.get(&used.name.1)
                && !std::mem::replace(&mut seen[inner], true)
            {
                stack.push((inner, 0));
            }
        }
    }
    let mut taken: Vec<Option<Composite>> = composites.into_iter().map(Some).collect();
    order
        .into_iter()
        .filter_map(|at| taken[at].take())
        .collect()
}

/// Where a list changes: the instruction, the place counting from 1 and the number of entries.
#[derive(Clone, Copy)]
struct Control {
    instruction: u8,
    index: usize,
    count: usize,
}

fn control(data: &[u8]) -> Result<Control, Bad> {
    let mut data = Subfields(data);
    let control = Control {
        instruction: short(data.u8())?,
        index: usize::from(short(data.u16())?),
        count: usize::from(short(data.u16())?),
    };
    if !matches!(control.instruction, INSERT | DELETE | MODIFY) || control.count == 0 {
        return Err(Damage::Control.into());
    }
    Ok(control)
}

/// The one control field of a tag, if the record has one.
fn one_control(fields: &[Field<'_>], tag: &[u8]) -> Result<Option<Control>, Bad> {
    let mut found = fields.iter().filter(|f| f.tag == tag);
    let first = found.next();
    if found.next().is_some() {
        return Err(Damage::Control.into());
    }
    first.map(|field| control(field.data)).transpose()
}

/// Changes a list as its control says. `new` are the entries the update record holds.
fn splice<T>(
    list: &mut Vec<T>,
    control: Control,
    new: Vec<T>,
    rework: &mut usize,
) -> Result<(), Bad> {
    let start = control.index.checked_sub(1).ok_or(Damage::Control)?;
    let held = if control.instruction == DELETE {
        0
    } else {
        control.count
    };
    if new.len() != held {
        return Err(Damage::Control.into());
    }
    let end = if control.instruction == INSERT {
        start
    } else {
        start + control.count
    };
    if start > list.len() || end > list.len() {
        return Err(Damage::Control.into());
    }
    spend(rework, list.len() - start + new.len())?;
    list.splice(start..end, new);
    Ok(())
}

/// Removes the first entry that matches, which must be there.
fn take_out<T>(
    list: &mut Vec<T>,
    rework: &mut usize,
    matches: impl FnMut(&T) -> bool,
) -> Result<(), Bad> {
    spend(rework, list.len())?;
    let at = list.iter().position(matches).ok_or(Damage::Control)?;
    list.remove(at);
    Ok(())
}

/// Each association with information that the record adds or removes.
fn information_associations(
    fields: &[Field<'_>],
    about: &mut Vec<u32>,
    rework: &mut usize,
) -> Result<(), Bad> {
    for field in fields.iter().filter(|f| f.tag == b"INAS") {
        let mut data = Subfields(field.data);
        let (kind, id) = records::name(&mut data)?;
        short(data.u32())?; // Association and role.
        if kind != INFORMATION {
            return Err(Damage::Pointer.into());
        }
        match short(data.u8())? {
            INSERT => about.push(id),
            DELETE => take_out(about, rework, |&held| held == id)?,
            MODIFY => {}
            _ => return Err(Damage::Control.into()),
        }
    }
    Ok(())
}

/// One attribute change: what it changes, under which earlier one, and how.
struct Step {
    name: String,
    /// Its place among those of its name, counting from 1.
    index: usize,
    code: u16,
}

/// Applies the `ATTR` fields to the attributes held.
fn attributes(
    held: &mut Vec<Node>,
    fields: &[Field<'_>],
    codes: &records::Codes,
    rework: &mut usize,
) -> Result<(), Bad> {
    for field in fields.iter().filter(|f| f.tag == b"ATTR") {
        let mut data = Subfields(field.data);
        // Each with the place of its parent in this list, from 1.
        let mut steps: Vec<(Step, usize)> = Vec::new();
        while !data.is_empty() {
            let code = short(data.u16())?;
            let index = usize::from(short(data.u16())?);
            let parent = usize::from(short(data.u16())?);
            let instruction = short(data.u8())?;
            let value = records::text(&mut data)?;
            let name = codes.get(&code).ok_or(Damage::Field)?.clone();
            // The path from the top, gathered from the parents.
            let mut path = Vec::new();
            let mut above = parent;
            while above > 0 {
                let (step, next) = steps.get(above - 1).ok_or(Damage::Field)?;
                path.push(step);
                // A parent is written before its parts, so this ends.
                if *next >= above || path.len() >= 16 {
                    return Err(Damage::Field.into());
                }
                above = *next;
            }
            path.reverse();
            let step = Step { name, index, code };
            apply_one(held, &path, &step, instruction, value, rework)?;
            steps.push((step, parent));
        }
        // Only now, so that each entry found its parent among all those of the name.
        spend(rework, held.len())?;
        prune(held);
    }
    Ok(())
}

/// The place in the list of the attribute that is `index` of the name.
fn place(list: &[Node], name: &str, index: usize) -> Option<usize> {
    list.iter()
        .enumerate()
        .filter(|(_, node)| node.name == name)
        .nth(index.checked_sub(1)?)
        .map(|(at, _)| at)
}

fn apply_one(
    list: &mut Vec<Node>,
    path: &[&Step],
    step: &Step,
    instruction: u8,
    value: String,
    rework: &mut usize,
) -> Result<(), Bad> {
    spend(rework, list.len())?;
    if let Some((first, rest)) = path.split_first() {
        let at = place(list, &first.name, first.index).ok_or(Damage::Control)?;
        apply_one(&mut list[at].parts, rest, step, instruction, value, rework)?;
        if instruction == DELETE && list[at].parts.is_empty() {
            list[at].emptied = true;
        }
        return Ok(());
    }
    let found = place(list, &step.name, step.index);
    match instruction {
        INSERT => {
            let at = found.or_else(|| {
                // After the last of its name, when it is to be one more.
                let count = list.iter().filter(|n| n.name == step.name).count();
                (step.index == count + 1)
                    .then(|| place(list, &step.name, count).map_or(list.len(), |at| at + 1))
            });
            let node = Node {
                code: step.code,
                name: step.name.clone(),
                text: value,
                parts: Vec::new(),
                emptied: false,
            };
            list.insert(at.ok_or(Damage::Control)?, node);
        }
        DELETE => {
            list.remove(found.ok_or(Damage::Control)?);
        }
        MODIFY => list[found.ok_or(Damage::Control)?].text = value,
        _ => return Err(Damage::Control.into()),
    }
    Ok(())
}

/// Drops each complex attribute that lost its last part, and each that this empties.
fn prune(list: &mut Vec<Node>) {
    list.retain_mut(|node| {
        let had = !node.parts.is_empty();
        prune(&mut node.parts);
        !(node.parts.is_empty() && node.text.is_empty() && (had || node.emptied))
    });
}

/// Applies a record that modifies.
fn modify(
    records: &mut Records,
    places: &HashMap<Name, usize>,
    codes: &General,
    change: &Change<'_>,
    number: u32,
    rework: &mut usize,
) -> Result<(), Bad> {
    let fields = &change.fields;
    let known = |tags: &[&[u8]]| {
        let known =
            |f: &Field<'_>| f.tag == b"0001" || f.tag == change.tag || tags.contains(&f.tag);
        if fields.iter().all(known) {
            Ok(())
        } else {
            Err(Bad::from(Damage::Field))
        }
    };
    let (kind, id) = change.name;
    if kind == INFORMATION {
        known(&[b"ATTR", b"INAS"])?;
        let held = records.informations.get_mut(&id).ok_or(Damage::Target)?;
        let class = change.class.and_then(|c| codes.informations.get(&c));
        if class.is_none_or(|class| *class != held.class) {
            return Err(Damage::Field.into());
        }
        return attributes(&mut held.attributes, fields, &codes.attributes, rework);
    }
    let at = *places.get(&change.name).ok_or(Damage::Target)?;
    match kind {
        POINT => {
            known(&[b"INAS", b"C2IT"])?;
            let point = records.points.get_mut(at).ok_or(Damage::Pointer)?;
            if let Some(data) = find(fields, b"C2IT") {
                let mut data = Subfields(data);
                point.at = (short(data.i32())?, short(data.i32())?);
            }
            (point.update, point.record) = (number, change.record);
            information_associations(fields, &mut point.about, rework)
        }
        MULTI_POINT => {
            known(&[b"INAS", b"COCC", b"C3IL"])?;
            let multi = records.multi_points.get_mut(at).ok_or(Damage::Pointer)?;
            let mut new = Vec::new();
            for field in fields.iter().filter(|f| f.tag == b"C3IL") {
                records::triples(field.data, &mut new)?;
            }
            match one_control(fields, b"COCC")? {
                Some(control) => splice(&mut multi.at, control, new, rework)?,
                None if new.is_empty() => {}
                None => return Err(Damage::Control.into()),
            }
            (multi.update, multi.record) = (number, change.record);
            information_associations(fields, &mut multi.about, rework)
        }
        CURVE => {
            known(&[b"INAS", b"PTAS", b"SECC", b"SEGH", b"COCC", b"C2IL"])?;
            let curve = records.curves.get_mut(at).ok_or(Damage::Pointer)?;
            records::entries(fields, b"PTAS", |data| {
                let (kind, point) = records::name(data)?;
                let which = short(data.u8())?;
                if kind != POINT || !matches!(which, 1..=3) {
                    return Err(Damage::Pointer.into());
                }
                for (end, bit) in curve.ends.iter_mut().zip([1, 2]) {
                    if which & bit != 0 {
                        *end = point;
                    }
                }
                Ok(())
            })?;
            segments(&mut curve.segments, fields, rework)?;
            (curve.update, curve.record) = (number, change.record);
            information_associations(fields, &mut curve.about, rework)
        }
        COMPOSITE => {
            known(&[b"INAS", b"CCOC", b"CUCO"])?;
            let composite = records.composites.get_mut(at).ok_or(Damage::Pointer)?;
            let mut new = Vec::new();
            records::entries(fields, b"CUCO", |data| {
                new.push(records::curve_use(data)?);
                Ok(())
            })?;
            match one_control(fields, b"CCOC")? {
                Some(control) => splice(&mut composite.parts, control, new, rework)?,
                None if new.is_empty() => {}
                None => return Err(Damage::Control.into()),
            }
            (composite.update, composite.record) = (number, change.record);
            Ok(())
        }
        SURFACE => {
            known(&[b"INAS", b"RIAS"])?;
            let surface = records.surfaces.get_mut(at).ok_or(Damage::Pointer)?;
            records::entries(fields, b"RIAS", |data| {
                let ring = records::curve_use(data)?;
                let usage = short(data.u8())?;
                match short(data.u8())? {
                    INSERT if matches!(usage, 1 | 2) => {
                        surface.rings.push((ring, usage == 2));
                        Ok(())
                    }
                    DELETE => take_out(&mut surface.rings, rework, |(held, _)| {
                        held.name == ring.name
                    }),
                    _ => Err(Damage::Control.into()),
                }
            })?;
            (surface.update, surface.record) = (number, change.record);
            Ok(())
        }
        _ => feature(records, at, codes, change, number, rework),
    }
}

/// A segment of an update record: how its positions change, and the positions.
type Segment = (Option<Control>, Vec<(i32, i32)>);

/// Changes the segments of a curve.
fn segments(
    held: &mut Vec<Vec<(i32, i32)>>,
    fields: &[Field<'_>],
    rework: &mut usize,
) -> Result<(), Bad> {
    let Some(which) = one_control(fields, b"SECC")? else {
        // Segments or positions without a word on where they go.
        return if fields
            .iter()
            .any(|f| matches!(f.tag, b"SEGH" | b"COCC" | b"C2IL"))
        {
            Err(Damage::Control.into())
        } else {
            Ok(())
        };
    };
    let mut new: Vec<Segment> = Vec::new();
    for field in fields {
        match field.tag {
            b"SEGH" => {
                records::segment(field.data)?;
                new.push((None, Vec::new()));
            }
            b"COCC" => {
                let last = new.last_mut().ok_or(Damage::Control)?;
                if last.0.replace(control(field.data)?).is_some() {
                    return Err(Damage::Control.into());
                }
            }
            b"C2IL" => records::pairs(field.data, &mut new.last_mut().ok_or(Damage::Control)?.1)?,
            _ => {}
        }
    }
    if which.instruction != MODIFY {
        if new.iter().any(|(control, _)| control.is_some()) {
            return Err(Damage::Control.into());
        }
        let new = new.into_iter().map(|(_, positions)| positions).collect();
        return splice(held, which, new, rework);
    }
    if new.len() != which.count {
        return Err(Damage::Control.into());
    }
    let first = which.index.checked_sub(1).ok_or(Damage::Control)?;
    for (offset, (control, positions)) in new.into_iter().enumerate() {
        let segment = held.get_mut(first + offset).ok_or(Damage::Control)?;
        splice(segment, control.ok_or(Damage::Control)?, positions, rework)?;
    }
    Ok(())
}

fn feature(
    records: &mut Records,
    at: usize,
    codes: &General,
    change: &Change<'_>,
    number: u32,
    rework: &mut usize,
) -> Result<(), Bad> {
    let fields = &change.fields;
    let allowed: [&[u8]; 8] = [
        b"0001", b"FRID", b"FOID", b"ATTR", b"INAS", b"SPAS", b"FASC", b"MASK",
    ];
    if !fields
        .iter()
        .all(|f| allowed.contains(&f.tag) || f.tag == b"THAS")
    {
        return Err(Damage::Field.into());
    }
    let feature = records.features.get_mut(at).ok_or(Damage::Pointer)?;
    let class = change.class.and_then(|c| codes.classes.get(&c));
    if class.is_none_or(|class| *class != feature.class) {
        return Err(Damage::Field.into());
    }
    if let Some(data) = find(fields, b"FOID")
        && records::object_identifier(data)? != feature.identifier
    {
        return Err(Damage::Field.into());
    }
    attributes(&mut feature.attributes, fields, &codes.attributes, rework)?;
    records::entries(fields, b"SPAS", |data| {
        let target = records::name(data)?;
        let orientation = short(data.u8())?;
        short(data.bytes(8))?; // Scales.
        match short(data.u8())? {
            INSERT => {
                feature.spatial.push((target, orientation));
                Ok(())
            }
            DELETE => take_out(&mut feature.spatial, rework, |(held, _)| *held == target),
            _ => Err(Damage::Control.into()),
        }
    })?;
    for field in fields.iter().filter(|f| f.tag == b"FASC") {
        let (link, instruction) = records::association(field.data, codes)?;
        let same = |held: &records::Association| {
            (held.target, &held.association, &held.role)
                == (link.target, &link.association, &link.role)
        };
        match instruction {
            INSERT => feature.links.push(link.clone()),
            DELETE => take_out(&mut feature.links, rework, same)?,
            // Only the association's own attributes change, which are not held.
            MODIFY => {
                spend(rework, feature.links.len())?;
                if !feature.links.iter().any(same) {
                    return Err(Damage::Control.into());
                }
            }
            _ => return Err(Damage::Control.into()),
        }
    }
    records::entries(fields, b"MASK", |data| {
        let target = records::name(data)?;
        let indicator = short(data.u8())?;
        match short(data.u8())? {
            INSERT if matches!(indicator, 1 | 2) => {
                feature.masks.push((target, indicator));
                Ok(())
            }
            DELETE => take_out(&mut feature.masks, rework, |&held| {
                held == (target, indicator)
            }),
            _ => Err(Damage::Control.into()),
        }
    })?;
    (feature.update, feature.record) = (number, change.record);
    Ok(())
}
