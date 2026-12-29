//! The records of a dataset, as written.

use std::collections::{HashMap, HashSet};

use crate::s57::iso8211::Field;
use crate::s57::subfields::Subfields;
use crate::s57::{Damage, Refusal, Unsupported};

use super::{Bad, short};

pub(super) const POINT: u8 = 110;
pub(super) const MULTI_POINT: u8 = 115;
pub(super) const CURVE: u8 = 120;
pub(super) const COMPOSITE: u8 = 125;
pub(super) const SURFACE: u8 = 130;
pub(super) const FEATURE: u8 = 100;
pub(super) const INFORMATION: u8 = 150;
const DATASET: u8 = 10;
const CRS: u8 = 15;

/// The record instructions. Every record of a base file inserts.
pub(super) const INSERT: u8 = 1;

/// The most levels of nesting of an attribute, and bytes of a name in a code table.
const DEEPEST: usize = 16;
const LONGEST_NAME: usize = 128;

/// A record's name: its kind and number.
pub(super) type Name = (u8, u32);

/// One of the tables that give the file's numbers their names.
pub(super) type Codes = HashMap<u16, String>;

/// What `DSID`, `DSSI` and the code tables say.
#[derive(Clone)]
pub(super) struct General {
    pub record: usize,
    pub name: String,
    /// The dataset edition and update, or nothing when it is not written as numbers.
    pub edition: Option<(u32, u32)>,
    pub issued: (u16, u8, u8),
    /// Added to a coordinate: longitude, latitude, depth.
    pub origin: [f64; 3],
    /// Divides a written coordinate.
    pub factor: [f64; 3],
    /// Information, point, multi point, curve, composite curve, surface and feature records.
    pub counts: [u32; 7],
    pub attributes: Codes,
    pub informations: Codes,
    pub classes: Codes,
    pub feature_associations: Codes,
    pub roles: Codes,
}

#[derive(Clone)]
pub(super) struct Datum {
    pub record: usize,
    /// `None` when the dataset names no vertical datum, `Some(None)` when not as a number.
    pub sounding: Option<Option<u8>>,
}

/// An attribute as its record holds it: its name, its value and, for a complex one, its parts.
/// The names are those of the file's own table, so that an update with other numbers can find it.
#[derive(Clone)]
pub(super) struct Node {
    pub code: u16,
    pub name: String,
    pub text: String,
    pub parts: Vec<Node>,
    /// An update took its last part; it is dropped when the field has been applied.
    pub emptied: bool,
}

/// An attribute with its path, and the same without the indexes of repeats.
pub(super) struct Written {
    pub code: u16,
    pub path: String,
    pub plain: String,
    pub text: String,
}

#[derive(Clone)]
pub(super) struct Point {
    /// The update that wrote it last; 0 is the base file.
    pub update: u32,
    pub record: usize,
    pub id: u32,
    /// Latitude and longitude as written.
    pub at: (i32, i32),
    /// The information records it is associated with.
    pub about: Vec<u32>,
}

#[derive(Clone)]
pub(super) struct Multi {
    /// The update that wrote it last; 0 is the base file.
    pub update: u32,
    pub record: usize,
    pub id: u32,
    /// Latitude, longitude and depth as written.
    pub at: Vec<(i32, i32, i32)>,
    pub about: Vec<u32>,
}

#[derive(Clone)]
pub(super) struct Curve {
    /// The update that wrote it last; 0 is the base file.
    pub update: u32,
    pub record: usize,
    pub id: u32,
    /// The points it names as its beginning and end.
    pub ends: [u32; 2],
    /// The positions of each of its segments.
    pub segments: Vec<Vec<(i32, i32)>>,
    pub about: Vec<u32>,
}

/// A curve or composite curve as another record uses it.
#[derive(Clone, Copy)]
pub(super) struct Use {
    pub name: Name,
    pub reversed: bool,
}

#[derive(Clone)]
pub(super) struct Composite {
    /// The update that wrote it last; 0 is the base file.
    pub update: u32,
    pub record: usize,
    pub id: u32,
    pub parts: Vec<Use>,
}

#[derive(Clone)]
pub(super) struct Surface {
    /// The update that wrote it last; 0 is the base file.
    pub update: u32,
    pub record: usize,
    pub id: u32,
    /// Each ring and whether it is a hole.
    pub rings: Vec<(Use, bool)>,
}

#[derive(Clone)]
pub(super) struct Association {
    pub target: u32,
    /// `None` when the file's table does not name the number.
    pub association: Option<String>,
    pub role: Option<String>,
}

#[derive(Clone)]
pub(super) struct Object {
    /// The update that wrote it last; 0 is the base file.
    pub update: u32,
    pub record: usize,
    pub id: u32,
    pub class: String,
    /// Producing agency, number and subdivision.
    pub identifier: (u16, u32, u16),
    pub attributes: Vec<Node>,
    pub spatial: Vec<(Name, u8)>,
    pub links: Vec<Association>,
    /// Curves and how each is masked.
    pub masks: Vec<(Name, u8)>,
}

#[derive(Clone)]
pub(super) struct Information {
    pub class: String,
    pub attributes: Vec<Node>,
}

#[derive(Default, Clone)]
pub(super) struct Records {
    pub general: Option<General>,
    pub datum: Option<Datum>,
    pub informations: HashMap<u32, Information>,
    pub points: Vec<Point>,
    pub multi_points: Vec<Multi>,
    pub curves: Vec<Curve>,
    pub composites: Vec<Composite>,
    pub surfaces: Vec<Surface>,
    pub features: Vec<Object>,
    /// The record version of each record that is there.
    pub versions: HashMap<Name, u16>,
    /// Whether the base file held just the records its header declares.
    pub counted: bool,
}

fn stuck() -> Bad {
    Bad::Damaged(Damage::Field)
}

pub(super) fn find<'a>(fields: &[Field<'a>], tag: &[u8]) -> Option<&'a [u8]> {
    fields.iter().find(|f| f.tag == tag).map(|f| f.data)
}

/// Passing over a field that is not known could lose a depth or a boundary.
pub(super) fn only(fields: &[Field<'_>], known: &[&[u8]]) -> Result<(), Bad> {
    // Fields that only update files have.
    if fields
        .iter()
        .any(|f| [b"COCC".as_slice(), b"SECC", b"CCOC"].contains(&f.tag))
    {
        return Err(Unsupported::Revision.into());
    }
    if fields
        .iter()
        .all(|f| f.tag == b"0001" || known.contains(&f.tag))
    {
        Ok(())
    } else {
        Err(Damage::Field.into())
    }
}

/// Each entry of every field of a tag.
pub(super) fn entries(
    fields: &[Field<'_>],
    tag: &[u8],
    mut read: impl FnMut(&mut Subfields<'_>) -> Result<(), Bad>,
) -> Result<(), Bad> {
    for field in fields.iter().filter(|f| f.tag == tag) {
        Subfields(field.data).each(stuck, &mut read)?;
    }
    Ok(())
}

pub(super) fn text(data: &mut Subfields<'_>) -> Result<String, Bad> {
    let bytes = short(data.text())?;
    short(std::str::from_utf8(bytes).ok().map(str::to_owned))
}

pub(super) fn name(data: &mut Subfields<'_>) -> Result<Name, Bad> {
    Ok((short(data.u8())?, short(data.u32())?))
}

/// The name, class (of an information or feature record), version and instruction that a
/// record's identifier field gives.
pub(super) fn head(data: &[u8], classed: bool) -> Result<(Name, Option<u16>, u16, u8), Bad> {
    let mut data = Subfields(data);
    let name = name(&mut data)?;
    let class = if classed {
        Some(short(data.u16())?)
    } else {
        None
    };
    Ok((name, class, short(data.u16())?, short(data.u8())?))
}

/// The number of a spatial record, which a base file inserts.
fn identifier(data: &[u8], kind: u8) -> Result<u32, Bad> {
    let mut data = Subfields(data);
    let (written, id) = name(&mut data)?;
    short(data.u16())?; // Version.
    inserts(&mut data)?;
    if written != kind {
        return Err(Damage::Field.into());
    }
    Ok(id)
}

fn inserts(data: &mut Subfields<'_>) -> Result<(), Bad> {
    if short(data.u8())? == INSERT {
        Ok(())
    } else {
        Err(Unsupported::Revision.into())
    }
}

fn pair(data: &mut Subfields<'_>) -> Result<(i32, i32), Bad> {
    Ok((short(data.i32())?, short(data.i32())?))
}

/// The attributes of one field, from where it stands, under their parents.
fn attributes(mut data: Subfields<'_>, codes: &Codes, into: &mut Vec<Node>) -> Result<(), Bad> {
    // Each as written, with the place of its parent and how deep it is.
    let mut list: Vec<(Node, usize, usize)> = Vec::new();
    while !data.is_empty() {
        let code = short(data.u16())?;
        short(data.u16())?; // Index, which the order gives.
        let parent = usize::from(short(data.u16())?);
        short(data.u8())?; // Instruction.
        let value = text(&mut data)?;
        let own = codes.get(&code).ok_or(Damage::Field)?;
        let depth = match parent.checked_sub(1) {
            None => 1,
            // A parent is written before its parts.
            Some(at) => list.get(at).ok_or(Damage::Field)?.2 + 1,
        };
        if depth > DEEPEST {
            return Err(Damage::Field.into());
        }
        let node = Node {
            code,
            name: own.clone(),
            text: value,
            parts: Vec::new(),
            emptied: false,
        };
        list.push((node, parent, depth));
    }
    // From the last, so that each has all its parts when it goes to its parent.
    let mut top = Vec::new();
    while let Some((mut node, parent, _)) = list.pop() {
        node.parts.reverse();
        match parent.checked_sub(1).and_then(|at| list.get_mut(at)) {
            Some((above, _, _)) => above.parts.push(node),
            None => top.push(node),
        }
    }
    into.extend(top.into_iter().rev());
    Ok(())
}

/// The attributes that have no parts, each with its path.
pub(super) fn flatten(nodes: &[Node]) -> Vec<Written> {
    fn walk(nodes: &[Node], above: Option<(&str, &str)>, into: &mut Vec<Written>) {
        let mut seen: HashMap<&str, usize> = HashMap::new();
        for node in nodes {
            let index = seen.entry(&node.name).or_default();
            *index += 1;
            let indexed = match *index {
                1 => node.name.clone(),
                n => format!("{}[{n}]", node.name),
            };
            let (path, plain) = match above {
                None => (indexed, node.name.clone()),
                Some((path, plain)) => (
                    format!("{path}.{indexed}"),
                    format!("{plain}.{}", node.name),
                ),
            };
            if node.parts.is_empty() {
                into.push(Written {
                    code: node.code,
                    path,
                    plain,
                    text: node.text.clone(),
                });
            } else {
                walk(&node.parts, Some((&path, &plain)), into);
            }
        }
    }
    let mut into = Vec::new();
    walk(nodes, None, &mut into);
    into
}

fn codes(data: Option<&[u8]>) -> Result<Codes, Bad> {
    let mut codes = Codes::new();
    Subfields(data.unwrap_or_default()).each(stuck, |data| {
        let name = text(data)?;
        let code = short(data.u16())?;
        if name.len() > LONGEST_NAME || codes.insert(code, name).is_some() {
            return Err(Damage::Field.into());
        }
        Ok(())
    })?;
    Ok(codes)
}

fn digits<T: std::str::FromStr>(text: &str) -> Option<T> {
    text.parse().ok()
}

pub(super) fn general(record: usize, fields: &[Field<'_>]) -> Result<General, Bad> {
    only(
        fields,
        &[
            b"DSID", b"DSSI", b"ATCS", b"ITCS", b"FTCS", b"IACS", b"FACS", b"ARCS",
        ],
    )?;
    let data = find(fields, b"DSID").ok_or(Damage::MissingRecord)?;
    let mut data = Subfields(data);
    if name(&mut data)?.0 != DATASET {
        return Err(Damage::Field.into());
    }
    text(&mut data)?; // Encoding specification.
    text(&mut data)?; // Its edition.
    let product = text(&mut data)?;
    let version = product
        .strip_prefix("INT.IHO.S-101.")
        .ok_or(Unsupported::Product)?;
    if !matches!(version.split('.').next(), Some("1" | "2")) {
        return Err(Unsupported::Edition.into());
    }
    text(&mut data)?; // Product edition.
    text(&mut data)?; // Application profile.
    let file = text(&mut data)?;
    text(&mut data)?; // Title.
    let issued = short(data.bytes(8))?;
    let issued = short(std::str::from_utf8(issued).ok())?;
    let part = |from: usize, to: usize| short(issued.get(from..to));
    let issued = (
        short(digits(part(0, 4)?))?,
        short(digits(part(4, 6)?))?,
        short(digits(part(6, 8)?))?,
    );
    text(&mut data)?; // Language.
    text(&mut data)?; // Abstract.
    let edition = text(&mut data)?;
    let (edition, update) = edition.split_once('.').unwrap_or((&edition, "0"));
    let edition = digits(edition).zip(digits(update));

    let structure = find(fields, b"DSSI").ok_or(Damage::MissingRecord)?;
    let mut structure = Subfields(structure);
    let mut origin = [0.0; 3];
    for axis in &mut origin {
        *axis = f64::from_le_bytes(short(structure.bytes(8).and_then(|b| b.try_into().ok()))?);
        if !axis.is_finite() {
            return Err(Damage::Coordinate.into());
        }
    }
    let mut factor = [0.0; 3];
    for axis in &mut factor {
        let written = short(structure.u32())?;
        if written == 0 {
            return Err(Damage::Factor.into());
        }
        *axis = f64::from(written);
    }
    let mut counts = [0; 7];
    for count in &mut counts {
        *count = short(structure.u32())?;
    }
    let name = file.split_once('.').map_or(&*file, |(name, _)| name);
    Ok(General {
        record,
        name: name.to_owned(),
        edition,
        issued,
        origin,
        factor,
        counts,
        attributes: codes(find(fields, b"ATCS"))?,
        informations: codes(find(fields, b"ITCS"))?,
        classes: codes(find(fields, b"FTCS"))?,
        feature_associations: codes(find(fields, b"FACS"))?,
        roles: codes(find(fields, b"ARCS"))?,
    })
}

pub(super) fn datum(record: usize, fields: &[Field<'_>]) -> Result<Datum, Bad> {
    only(
        fields,
        &[b"CSID", b"CRSH", b"CSAX", b"PROJ", b"GDAT", b"VDAT"],
    )?;
    let csid = find(fields, b"CSID").ok_or(Damage::MissingRecord)?;
    if name(&mut Subfields(csid))?.0 != CRS {
        return Err(Damage::Field.into());
    }
    // The first header is that of the horizontal system.
    let header = find(fields, b"CRSH").ok_or(Damage::MissingRecord)?;
    let mut header = Subfields(header);
    short(header.u8())?; // Index.
    let kind = short(header.u8())?;
    short(header.u8())?; // Coordinate system.
    let system = text(&mut header)?;
    let identifier = text(&mut header)?;
    let wgs84 = identifier == "4326" || system.replace(' ', "") == "WGS84";
    if !matches!(kind, 1 | 2) || !wgs84 {
        return Err(Unsupported::Datum.into());
    }
    let sounding = match find(fields, b"VDAT") {
        None => None,
        Some(vertical) => {
            let mut vertical = Subfields(vertical);
            text(&mut vertical)?; // Name.
            Some(digits(&text(&mut vertical)?))
        }
    };
    Ok(Datum { record, sounding })
}

impl Records {
    pub fn take(&mut self, record: usize, fields: &[Field<'_>]) -> Result<(), Bad> {
        let has = |tag: &[u8]| find(fields, tag).is_some();
        if has(b"DSID") {
            if self.general.replace(general(record, fields)?).is_some() {
                return Err(Damage::Field.into());
            }
        } else if has(b"CSID") {
            if self.datum.replace(datum(record, fields)?).is_some() {
                return Err(Damage::Field.into());
            }
        } else {
            // The names of the file's numbers are in the first record.
            let general = self.general.take().ok_or(Damage::MissingRecord)?;
            let added = self.add(&general, record, fields);
            self.general = Some(general);
            added?;
        }
        Ok(())
    }

    /// Takes a record that inserts, naming its codes by the tables of its file.
    pub fn add(&mut self, codes: &General, record: usize, fields: &[Field<'_>]) -> Result<(), Bad> {
        let has = |tag: &[u8]| find(fields, tag).is_some();
        let (tag, classed): (&[u8], bool) = if has(b"IRID") {
            self.information(codes, fields)?;
            (b"IRID", true)
        } else if has(b"PRID") {
            self.points.push(point(record, fields)?);
            (b"PRID", false)
        } else if has(b"MRID") {
            self.multi_points.push(multi_point(record, fields)?);
            (b"MRID", false)
        } else if has(b"CRID") {
            self.curves.push(curve(record, fields)?);
            (b"CRID", false)
        } else if has(b"CCID") {
            self.composites.push(composite(record, fields)?);
            (b"CCID", false)
        } else if has(b"SRID") {
            self.surfaces.push(surface(record, fields)?);
            (b"SRID", false)
        } else if has(b"FRID") {
            self.features.push(object(record, fields, codes)?);
            (b"FRID", true)
        } else {
            return Err(Damage::Field.into());
        };
        let (name, _, version, _) = head(find(fields, tag).ok_or(Damage::Field)?, classed)?;
        // A name used twice is found when the cell is built.
        self.versions.insert(name, version);
        Ok(())
    }

    fn information(&mut self, codes: &General, fields: &[Field<'_>]) -> Result<(), Bad> {
        only(fields, &[b"IRID", b"ATTR", b"INAS"])?;
        let data = find(fields, b"IRID").ok_or(Damage::Field)?;
        let ((kind, id), class, _, instruction) = head(data, true)?;
        if instruction != INSERT {
            return Err(Unsupported::Revision.into());
        }
        if kind != INFORMATION {
            return Err(Damage::Field.into());
        }
        let information = Information {
            class: class
                .and_then(|class| codes.informations.get(&class))
                .cloned()
                .unwrap_or_default(),
            attributes: tree(fields, &codes.attributes)?,
        };
        match self.informations.insert(id, information) {
            None => Ok(()),
            Some(_) => Err(Damage::DuplicateName.into()),
        }
    }

    /// Forgets the records of the names.
    pub fn remove(&mut self, gone: &HashSet<Name>) {
        let kept = |kind: u8, id: u32| !gone.contains(&(kind, id));
        self.points.retain(|r| kept(POINT, r.id));
        self.multi_points.retain(|r| kept(MULTI_POINT, r.id));
        self.curves.retain(|r| kept(CURVE, r.id));
        self.composites.retain(|r| kept(COMPOSITE, r.id));
        self.surfaces.retain(|r| kept(SURFACE, r.id));
        self.features.retain(|r| kept(FEATURE, r.id));
        self.informations.retain(|&id, _| kept(INFORMATION, id));
    }

    /// Whether the records are those the header declares. Fewer than declared is a loss, and
    /// refuses the cell. More than declared loses nothing, and some IHO test cells are so.
    pub fn check_counts(&self, general: &General) -> Result<bool, Refusal> {
        let held = [
            self.informations.len(),
            self.points.len(),
            self.multi_points.len(),
            self.curves.len(),
            self.composites.len(),
            self.surfaces.len(),
            self.features.len(),
        ];
        let counts = || general.counts.iter().map(|&n| u64::from(n)).zip(held);
        if counts().all(|(declared, held)| declared <= held as u64) {
            Ok(counts().all(|(declared, held)| declared == held as u64))
        } else {
            Err(Refusal::Damaged {
                record: None,
                damage: Damage::Counts,
            })
        }
    }
}

/// The information records that the association fields of a spatial record name.
pub(super) fn about(fields: &[Field<'_>]) -> Result<Vec<u32>, Bad> {
    fields
        .iter()
        .filter(|f| f.tag == b"INAS")
        .map(|field| {
            let (kind, id) = name(&mut Subfields(field.data))?;
            if kind == INFORMATION {
                Ok(id)
            } else {
                Err(Damage::Pointer.into())
            }
        })
        .collect()
}

fn point(record: usize, fields: &[Field<'_>]) -> Result<Point, Bad> {
    only(fields, &[b"PRID", b"INAS", b"C2IT"])?;
    let id = identifier(find(fields, b"PRID").ok_or(Damage::Field)?, POINT)?;
    let mut data = Subfields(find(fields, b"C2IT").ok_or(Damage::Field)?);
    Ok(Point {
        update: 0,
        record,
        id,
        at: pair(&mut data)?,
        about: about(fields)?,
    })
}

fn multi_point(record: usize, fields: &[Field<'_>]) -> Result<Multi, Bad> {
    only(fields, &[b"MRID", b"INAS", b"C3IL"])?;
    let id = identifier(find(fields, b"MRID").ok_or(Damage::Field)?, MULTI_POINT)?;
    let mut at = Vec::new();
    for field in fields.iter().filter(|f| f.tag == b"C3IL") {
        triples(field.data, &mut at)?;
    }
    Ok(Multi {
        update: 0,
        record,
        id,
        at,
        about: about(fields)?,
    })
}

fn curve(record: usize, fields: &[Field<'_>]) -> Result<Curve, Bad> {
    only(fields, &[b"CRID", b"INAS", b"PTAS", b"SEGH", b"C2IL"])?;
    let id = identifier(find(fields, b"CRID").ok_or(Damage::Field)?, CURVE)?;
    let mut ends = [None; 2];
    entries(fields, b"PTAS", |data| {
        let (kind, point) = name(data)?;
        let which = short(data.u8())?;
        if kind != POINT || !matches!(which, 1..=3) {
            return Err(Damage::Pointer.into());
        }
        for (end, bit) in ends.iter_mut().zip([1, 2]) {
            if which & bit != 0 && end.replace(point).is_some() {
                return Err(Damage::EndNode.into());
            }
        }
        Ok(())
    })?;
    let [Some(start), Some(end)] = ends else {
        return Err(Damage::EndNode.into());
    };
    let mut segments: Vec<Vec<(i32, i32)>> = Vec::new();
    for field in fields {
        if field.tag == b"SEGH" {
            segment(field.data)?;
            segments.push(Vec::new());
        } else if field.tag == b"C2IL" {
            if segments.is_empty() {
                segments.push(Vec::new());
            }
            if let Some(last) = segments.last_mut() {
                pairs(field.data, last)?;
            }
        }
    }
    Ok(Curve {
        update: 0,
        record,
        id,
        ends: [start, end],
        segments,
        about: about(fields)?,
    })
}

/// Checks the header of a segment.
pub(super) fn segment(data: &[u8]) -> Result<(), Bad> {
    if matches!(short(Subfields(data).u8())?, 1 | 3 | 4) {
        Ok(())
    } else {
        Err(Unsupported::Interpolation.into())
    }
}

/// The positions of a `C2IL` field.
pub(super) fn pairs(data: &[u8], into: &mut Vec<(i32, i32)>) -> Result<(), Bad> {
    Subfields(data).each(stuck, |data| {
        into.push(pair(data)?);
        Ok(())
    })
}

/// The depths of a `C3IL` field.
pub(super) fn triples(data: &[u8], into: &mut Vec<(i32, i32, i32)>) -> Result<(), Bad> {
    let mut data = Subfields(data);
    short(data.u8())?; // Vertical system.
    data.each(stuck, |data| {
        let (y, x) = pair(data)?;
        into.push((y, x, short(data.i32())?));
        Ok(())
    })
}

/// The attributes of a record.
pub(super) fn tree(fields: &[Field<'_>], codes: &Codes) -> Result<Vec<Node>, Bad> {
    let mut nodes = Vec::new();
    for field in fields.iter().filter(|f| f.tag == b"ATTR") {
        attributes(Subfields(field.data), codes, &mut nodes)?;
    }
    Ok(nodes)
}

pub(super) fn curve_use(data: &mut Subfields<'_>) -> Result<Use, Bad> {
    let name = name(data)?;
    let orientation = short(data.u8())?;
    if !matches!(name.0, CURVE | COMPOSITE) {
        return Err(Damage::Pointer.into());
    }
    if !matches!(orientation, 1 | 2) {
        return Err(Damage::Field.into());
    }
    Ok(Use {
        name,
        reversed: orientation == 2,
    })
}

fn composite(record: usize, fields: &[Field<'_>]) -> Result<Composite, Bad> {
    only(fields, &[b"CCID", b"INAS", b"CUCO"])?;
    let id = identifier(find(fields, b"CCID").ok_or(Damage::Field)?, COMPOSITE)?;
    let mut parts = Vec::new();
    entries(fields, b"CUCO", |data| {
        parts.push(curve_use(data)?);
        Ok(())
    })?;
    Ok(Composite {
        update: 0,
        record,
        id,
        parts,
    })
}

fn surface(record: usize, fields: &[Field<'_>]) -> Result<Surface, Bad> {
    only(fields, &[b"SRID", b"INAS", b"RIAS"])?;
    let id = identifier(find(fields, b"SRID").ok_or(Damage::Field)?, SURFACE)?;
    let mut rings = Vec::new();
    entries(fields, b"RIAS", |data| {
        let ring = curve_use(data)?;
        let usage = short(data.u8())?;
        short(data.u8())?; // Instruction.
        if !matches!(usage, 1 | 2) {
            return Err(Damage::Field.into());
        }
        rings.push((ring, usage == 2));
        Ok(())
    })?;
    Ok(Surface {
        update: 0,
        record,
        id,
        rings,
    })
}

fn object(record: usize, fields: &[Field<'_>], codes: &General) -> Result<Object, Bad> {
    only(
        fields,
        &[
            b"FRID", b"FOID", b"ATTR", b"INAS", b"SPAS", b"FASC", b"THAS", b"MASK",
        ],
    )?;
    let data = find(fields, b"FRID").ok_or(Damage::Field)?;
    let ((kind, id), class, _, instruction) = head(data, true)?;
    if instruction != INSERT {
        return Err(Unsupported::Revision.into());
    }
    if kind != FEATURE {
        return Err(Damage::Field.into());
    }
    let identifier = object_identifier(find(fields, b"FOID").ok_or(Damage::Field)?)?;
    let written = tree(fields, &codes.attributes)?;
    let mut spatial = Vec::new();
    entries(fields, b"SPAS", |data| {
        let target = name(data)?;
        let orientation = short(data.u8())?;
        short(data.bytes(9))?; // Scales and instruction.
        spatial.push((target, orientation));
        Ok(())
    })?;
    let mut links = Vec::new();
    for field in fields.iter().filter(|f| f.tag == b"FASC") {
        links.push(association(field.data, codes)?.0);
    }
    let mut masks = Vec::new();
    entries(fields, b"MASK", |data| {
        let target = name(data)?;
        let indicator = short(data.u8())?;
        short(data.u8())?; // Instruction.
        if !matches!(indicator, 1 | 2) {
            return Err(Damage::Field.into());
        }
        masks.push((target, indicator));
        Ok(())
    })?;
    Ok(Object {
        update: 0,
        record,
        id,
        class: class
            .and_then(|class| codes.classes.get(&class))
            .cloned()
            .ok_or(Damage::Field)?,
        identifier,
        attributes: written,
        spatial,
        links,
        masks,
    })
}

/// Producing agency, number and subdivision, of a `FOID` field.
pub(super) fn object_identifier(data: &[u8]) -> Result<(u16, u32, u16), Bad> {
    let mut data = Subfields(data);
    Ok((short(data.u16())?, short(data.u32())?, short(data.u16())?))
}

/// The association of a `FASC` field, and the instruction that goes with it.
pub(super) fn association(data: &[u8], codes: &General) -> Result<(Association, u8), Bad> {
    let mut data = Subfields(data);
    let (kind, target) = name(&mut data)?;
    if kind != FEATURE {
        return Err(Damage::Pointer.into());
    }
    let association = codes.feature_associations.get(&short(data.u16())?).cloned();
    let role = codes.roles.get(&short(data.u16())?).cloned();
    let link = Association {
        target,
        association,
        role,
    };
    Ok((link, short(data.u8())?))
}
