//! A base cell, `.000`: an S-57 edition 3.1 ENC in the binary implementation.
//!
//! The file is read in two passes. The first reads every record; the second turns the names that
//! records call each other by into the indexes of the model. Updates change the records between
//! the two, so the model's checks cover what they leave.

mod update;

pub(crate) use update::{Identity, identity, issued};

use std::collections::HashMap;

use chart::model::{
    Attribute, Behind, Cell, Code, Edge, EdgeUse, Fault, Feature, FeatureId, Geometry, Header,
    Link, Node, Quality, STRUCTURE_EQUIPMENT, SetValue, Sounding, SoundingGroup, THE_EQUIPMENT,
    THE_STRUCTURE, Typed, Value, Values,
};
use geodesy::Position;

use super::codes;
use super::convert;
use super::crc::crc32;
use super::derived;
use super::iso8211::{self, Field};
use super::subfields::Subfields;
use super::{Damage, MAX_BYTES, Refusal, Unsupported};

const ISOLATED: u8 = 110;
const CONNECTED: u8 = 120;
const EDGE: u8 = 130;
const FEATURE: u8 = 100;

/// Update instructions. Every record of a base file inserts.
const INSERT: u8 = 1;
const DELETE: u8 = 2;
const MODIFY: u8 = 3;

/// Exchange purposes: a new data set and a revision of one.
const BASE: u8 = 1;
const REVISION: u8 = 2;

/// Something in a cell that was read around. The cell is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Warning {
    /// Who signed the cell's files is not established (SPEC-0213).
    Unverified,
    /// A certificate that the cell's files are signed under is past its date (SPEC-0213).
    CertificateExpired,
    /// It took the place of a protected cell and nothing signs it (SPEC-0218).
    ReplacedProtected,
    /// A typed attribute holds what it cannot. Its value is unknown.
    Unreadable {
        /// The number of the update that wrote the record; 0 is the base file.
        update: u32,
        /// The record it is in.
        record: usize,
        /// The attribute's code.
        attribute: u16,
    },
    /// An attribute holds a value that S-101 does not allow. It is kept as written only.
    Disallowed {
        /// The number of the update that wrote the record; 0 is the base file.
        update: u32,
        /// The record it is in.
        record: usize,
        /// The attribute's code.
        attribute: u16,
    },
    /// The depths around some hazards were not derived: it would take more work than a cell
    /// may ask for.
    NotDerived {
        /// How many hazards are without them.
        features: usize,
    },
    /// A code in the header is not one the standard defines. Its value is unknown.
    UnreadableHeader {
        /// The record it is in.
        record: usize,
    },
    /// An update was not applied, so the cell is behind.
    UpdateRejected {
        /// Its number.
        update: u32,
        /// What is wrong with it.
        why: Refusal,
    },
    /// A link to a feature that the cell does not hold.
    LinkToNothing {
        /// The number of the update that wrote the record; 0 is the base file.
        update: u32,
        /// The record the link is in.
        record: usize,
    },
    /// A link to an identifier that more than one feature has.
    LinkAmbiguous {
        /// The number of the update that wrote the record; 0 is the base file.
        update: u32,
        /// The record the link is in.
        record: usize,
    },
}

/// A cell as read.
#[derive(Debug, Clone, PartialEq)]
pub struct Read {
    /// Its content.
    pub cell: Cell,
    /// What was read around.
    pub warnings: Vec<Warning>,
}

/// Why one record cannot be taken.
enum Bad {
    Damaged(Damage),
    Unsupported(Unsupported),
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

/// A record's name: its kind and number.
type Name = (u8, u32);

/// What `DSID` and `DSSI` say.
#[derive(Clone)]
struct Identification {
    record: usize,
    name: String,
    agency: u16,
    edition: u32,
    update: u32,
    issued: (u16, u8, u8),
    usage: u8,
    attribute_level: u8,
    national_level: u8,
    /// Meta, cartographic, geographic and collection features; isolated and connected nodes, edges
    /// and faces.
    counts: [u32; 8],
}

/// What `DSPM` says.
#[derive(Clone)]
struct Parameters {
    record: usize,
    scale: u32,
    vertical_datum: u8,
    sounding_datum: u8,
    coordinate_factor: f64,
    sounding_factor: f64,
}

#[derive(Clone)]
struct Vector {
    /// The update that last wrote it, 0 for the base file, and the record's place in that file.
    update: u32,
    record: usize,
    name: Name,
    version: u16,
    /// Latitude and longitude as written.
    points: Vec<(i32, i32)>,
    soundings: Vec<(i32, i32, i32)>,
    /// The nodes an edge names, with 1 for its beginning and 2 for its end.
    ends: Vec<(Name, u8)>,
    attributes: Vec<(u16, String)>,
}

/// A feature's pointer to a vector record, with its codes as written.
#[derive(Clone)]
struct Pointer {
    name: Name,
    orientation: u8,
    usage: u8,
    mask: u8,
}

#[derive(Clone)]
struct Object {
    update: u32,
    record: usize,
    number: u32,
    version: u16,
    primitive: u8,
    class: u16,
    id: FeatureId,
    attributes: Vec<(u16, String)>,
    national: Vec<(u16, String)>,
    links: Vec<Link>,
    spatial: Vec<Pointer>,
}

#[derive(Clone, Default)]
struct Records {
    identification: Option<Identification>,
    parameters: Option<Parameters>,
    vectors: Vec<Vector>,
    objects: Vec<Object>,
}

/// One update of a cell, as the catalogue lists it.
#[derive(Debug, Clone, Copy)]
pub struct Update<'a> {
    /// Its number: the file's extension.
    pub number: u32,
    /// Its bytes, or nothing when the file is not there.
    pub bytes: Option<&'a [u8]>,
    /// The catalogue's checksum, if it has one.
    pub checksum: Option<u32>,
}

/// Reads a base cell and applies its updates, in order. `checksum` is the catalogue's, if it has
/// one.
pub fn read_cell(
    bytes: &[u8],
    checksum: Option<u32>,
    updates: &[Update<'_>],
) -> Result<Read, Refusal> {
    check_file(bytes, checksum)?;
    let all = iso8211::records(bytes)?;
    let mut records = Records::default();
    for (index, fields) in all.iter().enumerate().skip(1) {
        records
            .take(index, fields)
            .map_err(|bad| refusal(Some(index), bad))?;
    }
    // The counts are of the base file, so they are checked before any update changes it.
    if let (Some(header), Some(_)) = (&records.identification, &records.parameters) {
        check_counts(&header.counts, &records.vectors, &records.objects)?;
    }
    let read = records.build(None)?;
    update::apply(records, read, updates)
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

fn refusal(record: Option<usize>, bad: Bad) -> Refusal {
    match bad {
        Bad::Damaged(damage) => Refusal::Damaged { record, damage },
        Bad::Unsupported(why) => Refusal::Unsupported(why),
    }
}

fn field<'a>(fields: &[Field<'a>], tag: &[u8]) -> Option<&'a [u8]> {
    fields.iter().find(|f| f.tag == tag).map(|f| f.data)
}

/// A field written twice would have one of its two read and the other lost.
fn once(fields: &[Field<'_>]) -> Result<(), Bad> {
    let twice = |(index, f): (usize, &Field<'_>)| fields[..index].iter().any(|g| g.tag == f.tag);
    if fields.iter().enumerate().any(twice) {
        return Err(Damage::Field.into());
    }
    Ok(())
}

/// Passing over a field that is not known could lose a depth or a boundary.
fn only(fields: &[Field<'_>], known: &[&[u8]]) -> Result<(), Bad> {
    let known = |f: &Field<'_>| f.tag == b"0001" || known.contains(&f.tag);
    if fields.iter().all(known) {
        Ok(())
    } else {
        Err(Damage::Field.into())
    }
}

impl Records {
    fn take(&mut self, record: usize, fields: &[Field<'_>]) -> Result<(), Bad> {
        // Fields that only update files have.
        if [b"VRPC", b"SGCC", b"FFPC", b"FSPC"]
            .iter()
            .any(|tag| field(fields, *tag).is_some())
        {
            return Err(Unsupported::Revision.into());
        }
        once(fields)?;
        if field(fields, b"DSID").or(field(fields, b"DSSI")).is_some() {
            only(fields, &[b"DSID", b"DSSI"])?;
            let (Some(data), Some(structure)) = (field(fields, b"DSID"), field(fields, b"DSSI"))
            else {
                return Err(Damage::MissingRecord.into());
            };
            let read = identification(record, data, structure, BASE)?;
            if self.identification.replace(read).is_some() {
                return Err(Damage::Field.into());
            }
        } else if let Some(data) = field(fields, b"DSPM") {
            only(fields, &[b"DSPM"])?;
            if self.parameters.replace(parameters(record, data)?).is_some() {
                return Err(Damage::Field.into());
            }
        } else if let Some(data) = field(fields, b"VRID") {
            only(fields, &[b"VRID", b"ATTV", b"VRPT", b"SG2D", b"SG3D"])?;
            let (vector, instruction) = vector(record, data, fields)?;
            if instruction != INSERT {
                return Err(Unsupported::Revision.into());
            }
            self.vectors.push(vector);
        } else if let Some(data) = field(fields, b"FRID") {
            only(
                fields,
                &[b"FRID", b"FOID", b"ATTF", b"NATF", b"FFPT", b"FSPT"],
            )?;
            // The levels of the text are in the header, which comes first.
            let header = self.identification.as_ref().ok_or(Damage::MissingRecord)?;
            let levels = (header.attribute_level, header.national_level);
            let (object, instruction) = object(record, data, fields, levels)?;
            if instruction != INSERT {
                return Err(Unsupported::Revision.into());
            }
            self.objects.push(object);
        } else {
            return Err(Damage::Field.into());
        }
        Ok(())
    }

    fn build(&self, behind: Option<Behind>) -> Result<Read, Refusal> {
        let missing = Refusal::Damaged {
            record: None,
            damage: Damage::MissingRecord,
        };
        let (Some(identification), Some(parameters)) = (&self.identification, &self.parameters)
        else {
            return Err(missing);
        };
        let mut warnings = Vec::new();
        let usage = code(identification.usage, 1..=6);
        if usage == Value::Unknown {
            warnings.push(Warning::UnreadableHeader {
                record: identification.record,
            });
        }
        let scale = match parameters.scale {
            0 => Value::Unknown,
            scale => Value::Given(scale),
        };
        let vertical_datum = code(parameters.vertical_datum, 1..=30);
        let sounding_datum = code(parameters.sounding_datum, 1..=30);
        if scale == Value::Unknown
            || vertical_datum == Value::Unknown
            || sounding_datum == Value::Unknown
        {
            warnings.push(Warning::UnreadableHeader {
                record: parameters.record,
            });
        }
        let spatial = Spatial::new(&self.vectors, parameters, &mut warnings)?;
        let mut features = Vec::with_capacity(self.objects.len());
        let mut identifiers: HashMap<FeatureId, u32> = HashMap::new();
        for object in &self.objects {
            *identifiers.entry(object.id).or_default() += 1;
        }
        let mut names = HashMap::new();
        for object in &self.objects {
            let at = |bad| refusal(Some(object.record), bad);
            if names.insert(object.number, ()).is_some() {
                return Err(at(Damage::DuplicateName.into()));
            }
            for link in &object.links {
                match identifiers.get(&link.target) {
                    None => warnings.push(Warning::LinkToNothing {
                        update: object.update,
                        record: object.record,
                    }),
                    Some(1) => {}
                    Some(_) => warnings.push(Warning::LinkAmbiguous {
                        update: object.update,
                        record: object.record,
                    }),
                }
            }
            features.push(feature(object, &spatial, &mut warnings).map_err(at)?);
        }
        convert::nest_topmarks(&mut features);
        convert::build(&mut features);
        let header = Header {
            name: identification.name.clone(),
            agency: identification.agency,
            edition: identification.edition,
            update: identification.update,
            issued: identification.issued,
            behind,
            usage,
            scale,
            vertical_datum,
            sounding_datum,
            signing: Default::default(),
        };
        let mut cell = Cell::new(
            header,
            spatial.nodes,
            spatial.edges,
            spatial.sounding_groups,
            features,
        )
        .map_err(|bad| Refusal::Damaged {
            record: bad
                .feature
                .and_then(|i| self.objects.get(i))
                .map(|o| o.record),
            damage: match bad.fault {
                Fault::Missing => Damage::Pointer,
                Fault::Open => Damage::Ring,
                Fault::Repeated => Damage::Repeated,
            },
        })?;
        let (depths, left) = derived::depths(&cell);
        for (feature, attributes) in depths {
            cell.add_attributes(feature, attributes);
        }
        if left > 0 {
            warnings.push(Warning::NotDerived { features: left });
        }
        Ok(Read { cell, warnings })
    }
}

/// A coded value of the header, unknown when the standard does not define it.
fn code(written: u8, defined: std::ops::RangeInclusive<u8>) -> Value<u8> {
    if defined.contains(&written) {
        Value::Given(written)
    } else {
        Value::Unknown
    }
}

fn check_counts(
    declared: &[u32; 8],
    vectors: &[Vector],
    objects: &[Object],
) -> Result<(), Refusal> {
    let [
        meta,
        cartographic,
        geographic,
        collection,
        isolated,
        connected,
        edges,
        faces,
    ] = *declared;
    let held = |kind| vectors.iter().filter(|v| v.name.0 == kind).count() as u64;
    let features = [meta, cartographic, geographic, collection]
        .iter()
        .map(|&n| u64::from(n))
        .sum::<u64>();
    if features != objects.len() as u64
        || u64::from(isolated) != held(ISOLATED)
        || u64::from(connected) != held(CONNECTED)
        || u64::from(edges) != held(EDGE)
        || faces != 0
    {
        return Err(Refusal::Damaged {
            record: None,
            damage: Damage::Counts,
        });
    }
    Ok(())
}

fn digits<T: std::str::FromStr>(text: &[u8]) -> Result<T, Bad> {
    short(std::str::from_utf8(text).ok().and_then(|t| t.parse().ok()))
}

fn identification(
    record: usize,
    data: &[u8],
    structure: &[u8],
    purpose: u8,
) -> Result<Identification, Bad> {
    let mut data = Subfields(data);
    short(data.bytes(5))?; // Record name and number.
    let exchange_purpose = short(data.u8())?;
    let usage = short(data.u8())?;
    let file = short(data.text())?;
    let edition = digits(short(data.text())?)?;
    let update = digits(short(data.text())?)?;
    short(data.bytes(8))?; // The date updates are applied from.
    let issued = short(data.bytes(8))?;
    let issued = (
        digits(&issued[..4])?,
        digits(&issued[4..6])?,
        digits(&issued[6..])?,
    );
    let standard = short(data.bytes(4))?;
    let product = short(data.u8())?;
    short(data.text())?; // Product specification edition.
    short(data.text())?; // Its identification.
    short(data.u8())?; // Application profile.
    let agency = short(data.u16())?;
    if standard != b"03.1" {
        return Err(Unsupported::Edition.into());
    }
    if product != 1 {
        return Err(Unsupported::Product.into());
    }
    if exchange_purpose != purpose {
        return Err(Unsupported::Revision.into());
    }

    let mut structure = Subfields(structure);
    short(structure.u8())?; // Data structure.
    let attribute_level = short(structure.u8())?;
    let national_level = short(structure.u8())?;
    let mut counts = [0; 8];
    for count in &mut counts {
        *count = short(structure.u32())?;
    }
    if attribute_level > 1 || national_level > 2 {
        return Err(Damage::Field.into());
    }
    let file = short(std::str::from_utf8(file).ok())?;
    let name = file.split_once('.').map_or(file, |(name, _)| name);
    Ok(Identification {
        record,
        name: name.to_owned(),
        agency,
        edition,
        update,
        issued,
        usage,
        attribute_level,
        national_level,
        counts,
    })
}

fn parameters(record: usize, data: &[u8]) -> Result<Parameters, Bad> {
    let mut data = Subfields(data);
    short(data.bytes(5))?; // Record name and number.
    let horizontal_datum = short(data.u8())?;
    let vertical_datum = short(data.u8())?;
    let sounding_datum = short(data.u8())?;
    let scale = short(data.u32())?;
    let depth_units = short(data.u8())?;
    let height_units = short(data.u8())?;
    let accuracy_units = short(data.u8())?;
    let coordinate_units = short(data.u8())?;
    let coordinate_factor = short(data.u32())?;
    let sounding_factor = short(data.u32())?;
    if horizontal_datum != 2 {
        return Err(Unsupported::Datum.into());
    }
    if [depth_units, height_units, accuracy_units, coordinate_units] != [1; 4] {
        return Err(Unsupported::Units.into());
    }
    if coordinate_factor == 0 || sounding_factor == 0 {
        return Err(Damage::Factor.into());
    }
    Ok(Parameters {
        record,
        scale,
        vertical_datum,
        sounding_datum,
        coordinate_factor: f64::from(coordinate_factor),
        sounding_factor: f64::from(sounding_factor),
    })
}

fn name(data: &mut Subfields<'_>) -> Result<Name, Bad> {
    Ok((short(data.u8())?, short(data.u32())?))
}

/// A vector record and its update instruction.
fn vector(record: usize, data: &[u8], fields: &[Field<'_>]) -> Result<(Vector, u8), Bad> {
    let mut data = Subfields(data);
    let own = name(&mut data)?;
    let version = short(data.u16())?;
    let instruction = short(data.u8())?;
    if ![ISOLATED, CONNECTED, EDGE].contains(&own.0) {
        return Err(Damage::Field.into());
    }
    let mut vector = Vector {
        update: 0,
        record,
        name: own,
        version,
        points: Vec::new(),
        soundings: Vec::new(),
        ends: Vec::new(),
        // These are numbers, so text of one byte a character.
        attributes: pairs(field(fields, b"ATTV").unwrap_or_default(), 1)?,
    };
    for part in fields {
        let data = Subfields(part.data);
        match part.tag {
            b"SG2D" => {
                data.each(stuck, |data| {
                    vector.points.push((short(data.i32())?, short(data.i32())?));
                    Ok(())
                })?;
            }
            b"SG3D" => {
                data.each(stuck, |data| {
                    let point = (short(data.i32())?, short(data.i32())?, short(data.i32())?);
                    vector.soundings.push(point);
                    Ok(())
                })?;
            }
            b"VRPT" => {
                data.each(stuck, |data| {
                    let node = name(data)?;
                    short(data.bytes(2))?; // Orientation and usage.
                    let topology = short(data.u8())?;
                    short(data.u8())?; // Mask.
                    vector.ends.push((node, topology));
                    Ok(())
                })?;
            }
            _ => {}
        }
    }
    // Soundings are positions of their own: not beside others, and never an edge's.
    if !vector.soundings.is_empty() && (own.0 == EDGE || !vector.points.is_empty()) {
        return Err(Damage::Field.into());
    }
    Ok((vector, instruction))
}

/// A feature record and its update instruction. `levels` are those of the attributes and the
/// national attributes.
fn object(
    record: usize,
    data: &[u8],
    fields: &[Field<'_>],
    levels: (u8, u8),
) -> Result<(Object, u8), Bad> {
    let mut data = Subfields(data);
    let (kind, number) = name(&mut data)?;
    let primitive = short(data.u8())?;
    short(data.u8())?; // Group.
    let class = short(data.u16())?;
    let version = short(data.u16())?;
    let instruction = short(data.u8())?;
    if kind != FEATURE || !matches!(primitive, 1..=3 | 255) {
        return Err(Damage::Field.into());
    }
    // A record that deletes a feature holds nothing but its name.
    let id = if instruction == DELETE {
        FeatureId {
            agency: 0,
            number: 0,
            subdivision: 0,
        }
    } else {
        let mut identifier = Subfields(field(fields, b"FOID").ok_or(Damage::Field)?);
        FeatureId {
            agency: short(identifier.u16())?,
            number: short(identifier.u32())?,
            subdivision: short(identifier.u16())?,
        }
    };
    let text = |tag: &[u8], level| pairs(field(fields, tag).unwrap_or_default(), level);
    let mut object = Object {
        update: 0,
        record,
        number,
        version,
        primitive,
        class,
        id,
        attributes: text(b"ATTF", levels.0)?,
        national: text(b"NATF", levels.1)?,
        links: Vec::new(),
        spatial: Vec::new(),
    };
    for part in fields {
        let data = Subfields(part.data);
        match part.tag {
            b"FFPT" => {
                data.each(stuck, |data| {
                    let target = FeatureId {
                        agency: short(data.u16())?,
                        number: short(data.u32())?,
                        subdivision: short(data.u16())?,
                    };
                    // What the other is: a master, a slave or a peer.
                    let role = match short(data.u8())? {
                        1 => Some(THE_STRUCTURE),
                        2 => Some(THE_EQUIPMENT),
                        3 => None,
                        _ => return Err(Damage::Field.into()),
                    };
                    short(data.text())?; // Comment.
                    object.links.push(Link {
                        target,
                        association: role.map(|_| STRUCTURE_EQUIPMENT.into()),
                        role: role.map(Into::into),
                    });
                    Ok(())
                })?;
            }
            b"FSPT" => {
                data.each(stuck, |data| {
                    let name = name(data)?;
                    object.spatial.push(Pointer {
                        name,
                        orientation: short(data.u8())?,
                        usage: short(data.u8())?,
                        mask: short(data.u8())?,
                    });
                    Ok(())
                })?;
            }
            _ => {}
        }
    }
    Ok((object, instruction))
}

/// An entry of a repeating field that takes none of it.
fn stuck() -> Bad {
    Bad::Damaged(Damage::Field)
}

/// The attributes of a field, as code and text.
fn pairs(data: &[u8], level: u8) -> Result<Vec<(u16, String)>, Bad> {
    let data = Subfields(data);
    let mut pairs = Vec::new();
    data.each(stuck, |data| {
        let code = short(data.u16())?;
        pairs.push((code, short(data.text_at(level))?));
        Ok(())
    })?;
    Ok(pairs)
}

/// Where a vector record is in the model.
#[derive(Clone, Copy)]
enum Place {
    Node(usize),
    Soundings(usize),
    Edge(usize),
}

struct Spatial {
    nodes: Vec<Node>,
    edges: Vec<Edge>,
    sounding_groups: Vec<SoundingGroup>,
    places: HashMap<Name, Place>,
}

impl Spatial {
    fn new(
        vectors: &[Vector],
        parameters: &Parameters,
        warnings: &mut Vec<Warning>,
    ) -> Result<Self, Refusal> {
        let mut spatial = Self {
            nodes: Vec::new(),
            edges: Vec::new(),
            sounding_groups: Vec::new(),
            places: HashMap::with_capacity(vectors.len()),
        };
        // Nodes first: an edge may come before the nodes it names.
        let (edges, nodes): (Vec<_>, Vec<_>) = vectors.iter().partition(|v| v.name.0 == EDGE);
        for vector in nodes.into_iter().chain(edges) {
            spatial
                .add(vector, parameters, warnings)
                .map_err(|bad| refusal(Some(vector.record), bad))?;
        }
        Ok(spatial)
    }

    fn add(
        &mut self,
        vector: &Vector,
        parameters: &Parameters,
        warnings: &mut Vec<Warning>,
    ) -> Result<(), Bad> {
        let position = |latitude: i32, longitude: i32| {
            let latitude = f64::from(latitude) / parameters.coordinate_factor;
            let longitude = f64::from(longitude) / parameters.coordinate_factor;
            // `from_degrees` wraps a longitude, which here would hide a fault.
            if longitude.abs() > 180.0 {
                return Err(Bad::from(Damage::Coordinate));
            }
            Position::from_degrees(latitude, longitude).map_err(|_| Damage::Coordinate.into())
        };
        let quality = quality(vector, warnings)?;
        let points = vector
            .points
            .iter()
            .map(|&(y, x)| position(y, x))
            .collect::<Result<Vec<_>, _>>()?;
        let place = if vector.name.0 == EDGE {
            let [start, end] = [1, 2].map(|wanted| self.end(&vector.ends, wanted));
            self.edges.push(Edge {
                start: start?,
                end: end?,
                between: points,
                quality,
            });
            Place::Edge(self.edges.len() - 1)
        } else if !vector.soundings.is_empty() {
            let soundings = vector
                .soundings
                .iter()
                .map(|&(y, x, z)| {
                    Ok(Sounding {
                        position: position(y, x)?,
                        depth: f64::from(z) / parameters.sounding_factor,
                    })
                })
                .collect::<Result<Vec<_>, Bad>>()?;
            self.sounding_groups
                .push(SoundingGroup { soundings, quality });
            Place::Soundings(self.sounding_groups.len() - 1)
        } else {
            let [position] = points[..] else {
                return Err(Damage::Field.into());
            };
            self.nodes.push(Node { position, quality });
            Place::Node(self.nodes.len() - 1)
        };
        match self.places.insert(vector.name, place) {
            None => Ok(()),
            Some(_) => Err(Damage::DuplicateName.into()),
        }
    }

    /// The node that an edge names as its beginning (1) or end (2).
    fn end(&self, ends: &[(Name, u8)], wanted: u8) -> Result<usize, Bad> {
        let mut named = ends.iter().filter(|(_, topology)| *topology == wanted);
        let (Some((name, _)), None) = (named.next(), named.next()) else {
            return Err(Damage::EndNode.into());
        };
        match self.places.get(name) {
            Some(Place::Node(node)) if name.0 == CONNECTED => Ok(*node),
            _ => Err(Damage::Pointer.into()),
        }
    }

    fn geometry(&self, primitive: u8, pointers: &[Pointer]) -> Result<Geometry, Bad> {
        if primitive == 255 {
            return if pointers.is_empty() {
                Ok(Geometry::None)
            } else {
                Err(Damage::Pointer.into())
            };
        }
        let places = pointers
            .iter()
            .map(|p| self.places.get(&p.name).map(|&place| (place, p)))
            .collect::<Option<Vec<_>>>()
            .ok_or(Damage::Pointer)?;
        let Some(&(first, _)) = places.first() else {
            return Err(Damage::Pointer.into());
        };
        if primitive == 1 {
            return match first {
                Place::Node(node) if places.len() == 1 => Ok(Geometry::Point(node)),
                _ => places
                    .iter()
                    .map(|&(place, _)| match place {
                        Place::Soundings(group) => Ok(group),
                        _ => Err(Bad::from(Damage::Pointer)),
                    })
                    .collect::<Result<_, _>>()
                    .map(Geometry::Soundings),
            };
        }
        let uses = places
            .iter()
            .map(|&(place, pointer)| {
                let Place::Edge(edge) = place else {
                    return Err(Bad::from(Damage::Pointer));
                };
                // A line's edges need no usage; an area's say which ring they are.
                let usage_said = matches!(pointer.usage, 1..=3);
                if !matches!(pointer.orientation, 1 | 2)
                    || !(usage_said || (primitive == 2 && pointer.usage == 255))
                    || !matches!(pointer.mask, 1 | 2 | 255)
                {
                    return Err(Damage::Field.into());
                }
                let used = EdgeUse {
                    edge,
                    reversed: pointer.orientation == 2,
                    data_limit: pointer.usage == 3,
                    masked: pointer.mask == 1,
                };
                Ok((used, pointer.usage))
            })
            .collect::<Result<Vec<_>, _>>()?;
        if primitive == 2 {
            return Ok(Geometry::Lines(self.runs(uses.iter().map(|&(u, _)| u))));
        }
        // An area: the outer ring is usage 1, or 3 where the data limit cuts it; holes are 2.
        let ring_of = |inner: bool| {
            uses.iter()
                .filter(move |&&(_, usage)| (usage == 2) == inner)
                .map(|&(used, _)| used)
        };
        let mut outer = self.rings(ring_of(false))?;
        let (Some(outer), true) = (outer.pop(), outer.is_empty()) else {
            return Err(Damage::Ring.into());
        };
        let holes = self.rings(ring_of(true))?;
        Ok(Geometry::Area { outer, holes })
    }

    /// The nodes a use runs from and to. The edge is one of those held.
    fn ends_of(&self, used: EdgeUse) -> (usize, usize) {
        let edge = &self.edges[used.edge];
        if used.reversed {
            (edge.end, edge.start)
        } else {
            (edge.start, edge.end)
        }
    }

    /// Edges in order, split where one does not start at the node the last ended at.
    fn runs(&self, uses: impl Iterator<Item = EdgeUse>) -> Vec<Vec<EdgeUse>> {
        let mut runs: Vec<Vec<EdgeUse>> = Vec::new();
        let mut at = None;
        for used in uses {
            let (from, to) = self.ends_of(used);
            match runs.last_mut() {
                Some(run) if at == Some(from) => run.push(used),
                _ => runs.push(vec![used]),
            }
            at = Some(to);
        }
        runs
    }

    /// Edges in order, each ring ending when it is back at the node it started from.
    fn rings(&self, uses: impl Iterator<Item = EdgeUse>) -> Result<Vec<Vec<EdgeUse>>, Bad> {
        let mut rings = Vec::new();
        let mut ring = Vec::new();
        let mut ends = None;
        for used in uses {
            let (from, to) = self.ends_of(used);
            let start = match ends {
                None => from,
                Some((start, last)) if last == from => start,
                Some(_) => return Err(Damage::Ring.into()),
            };
            ring.push(used);
            if to == start {
                rings.push(std::mem::take(&mut ring));
                ends = None;
            } else {
                ends = Some((start, to));
            }
        }
        if ring.is_empty() {
            Ok(rings)
        } else {
            Err(Damage::Ring.into())
        }
    }
}

/// The quality of position that a vector record states.
fn quality(vector: &Vector, warnings: &mut Vec<Warning>) -> Result<Quality, Bad> {
    let mut quality = Quality::default();
    let mut seen = Vec::new();
    for &(attribute, ref text) in &vector.attributes {
        if ![401, 402].contains(&attribute) {
            continue;
        }
        // Two values for one attribute: neither can be trusted.
        if seen.contains(&attribute) {
            return Err(Damage::Field.into());
        }
        seen.push(attribute);
        let readable = if attribute == 401 {
            let mut values = Values::default();
            let readable = values.set(Typed::PositionAccuracy, text).is_ok();
            quality.accuracy = values.position_accuracy;
            readable
        } else {
            quality.position = match text.parse() {
                Ok(code @ 1..=11) => Value::Given(code),
                _ => Value::Unknown,
            };
            text.is_empty() || quality.position != Value::Unknown
        };
        if !readable {
            warnings.push(Warning::Unreadable {
                update: vector.update,
                record: vector.record,
                attribute,
            });
        }
    }
    Ok(quality)
}

fn feature(
    object: &Object,
    spatial: &Spatial,
    warnings: &mut Vec<Warning>,
) -> Result<Feature, Bad> {
    let mut values = Values::default();
    let mut written = Vec::new();
    let mut seen = Vec::new();
    let mut held = Vec::new();
    for &(code, ref text) in &object.attributes {
        written.push(Attribute {
            code: Code::Number(code),
            text: text.clone(),
            national: false,
        });
        let Some(which) = codes::typed(code) else {
            continue;
        };
        // Two values for one attribute: neither can be trusted.
        if seen.contains(&which) {
            return Err(Damage::Field.into());
        }
        seen.push(which);
        if values.set(which, text).is_ok() {
            held.push(code);
        } else {
            warnings.push(Warning::Unreadable {
                update: object.update,
                record: object.record,
                attribute: code,
            });
        }
    }
    for (code, text) in &object.national {
        written.push(Attribute {
            code: Code::Number(*code),
            text: text.clone(),
            national: true,
        });
    }
    let geometry = spatial.geometry(object.primitive, &object.spatial)?;
    let shape = match &geometry {
        Geometry::Point(_) | Geometry::Soundings(_) => Some(convert::Shape::Point),
        Geometry::Lines(_) => Some(convert::Shape::Line),
        Geometry::Area { .. } => Some(convert::Shape::Area),
        Geometry::None => None,
    };
    let converted = convert::convert(object.class, shape, &written, &held);
    for attribute in converted.disallowed {
        warnings.push(Warning::Disallowed {
            update: object.update,
            record: object.record,
            attribute,
        });
    }
    // A limit of the collision regulations is a line: the boundary of the area it is written as.
    let geometry = match geometry {
        Geometry::Area { outer, holes } if &*converted.name == "CollisionRegulationsLimit" => {
            Geometry::Lines(std::iter::once(outer).chain(holes).collect())
        }
        other => other,
    };
    Ok(Feature {
        id: object.id,
        class: codes::class(object.class),
        source: Code::Number(object.class),
        name: converted.name,
        geometry,
        values,
        attributes: converted.attributes,
        written,
        links: object.links.clone(),
    })
}
