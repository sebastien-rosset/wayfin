//! A base cell, `.000`: an S-57 edition 3.1 ENC in the binary implementation.
//!
//! The file is read in two passes. The first reads every record; the second turns the names that
//! records call each other by into the indexes of the model.

use std::collections::HashMap;

use chart::model::{
    Attribute, Cell, Code, Edge, EdgeUse, Fault, Feature, FeatureId, Geometry, Header, Link, Node,
    Quality, Relation, Sounding, SoundingGroup, Value, Values,
};
use geodesy::Position;

use super::codes;
use super::crc::crc32;
use super::iso8211::{self, Field};
use super::subfields::Subfields;
use super::{Damage, MAX_BYTES, Refusal, Unsupported};

const ISOLATED: u8 = 110;
const CONNECTED: u8 = 120;
const EDGE: u8 = 130;
const FEATURE: u8 = 100;

/// Something in a cell that was read around. The cell is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Warning {
    /// A typed attribute holds what it cannot. Its value is unknown.
    Unreadable {
        /// The record it is in.
        record: usize,
        /// The attribute's code.
        attribute: u16,
    },
    /// A code in the header is not one the standard defines. Its value is unknown.
    UnreadableHeader {
        /// The record it is in.
        record: usize,
    },
    /// A link to a feature that the cell does not hold.
    LinkToNothing {
        /// The record the link is in.
        record: usize,
    },
    /// A link to an identifier that more than one feature has.
    LinkAmbiguous {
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
struct Identification {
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
struct Parameters {
    scale: u32,
    vertical_datum: u8,
    sounding_datum: u8,
    coordinate_factor: f64,
    sounding_factor: f64,
}

struct Vector<'a> {
    record: usize,
    name: Name,
    /// Latitude and longitude as written.
    points: Vec<(i32, i32)>,
    soundings: Vec<(i32, i32, i32)>,
    /// The nodes an edge names, with 1 for its beginning and 2 for its end.
    ends: Vec<(Name, u8)>,
    attributes: Option<&'a [u8]>,
}

struct Pointer {
    name: Name,
    reversed: bool,
    usage: u8,
    masked: bool,
}

struct Object<'a> {
    record: usize,
    number: u32,
    primitive: u8,
    class: u16,
    id: FeatureId,
    attributes: Option<&'a [u8]>,
    national: Option<&'a [u8]>,
    links: Vec<Link>,
    spatial: Vec<Pointer>,
}

#[derive(Default)]
struct Records<'a> {
    identification: Option<Identification>,
    parameters: Option<Parameters>,
    vectors: Vec<Vector<'a>>,
    objects: Vec<Object<'a>>,
}

/// Reads a base cell. `checksum` is the catalogue's, if it has one.
pub fn read_cell(bytes: &[u8], checksum: Option<u32>) -> Result<Read, Refusal> {
    if bytes.len() > MAX_BYTES {
        return Err(Refusal::TooLarge);
    }
    if checksum.is_some_and(|expected| expected != crc32(bytes)) {
        return Err(Refusal::Checksum);
    }
    let all = iso8211::records(bytes)?;
    let mut records = Records::default();
    for (index, fields) in all.iter().enumerate().skip(1) {
        records
            .take(index, fields)
            .map_err(|bad| refusal(Some(index), bad))?;
    }
    records.build()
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

impl<'a> Records<'a> {
    fn take(&mut self, record: usize, fields: &[Field<'a>]) -> Result<(), Bad> {
        // Fields that only update files have.
        if [b"VRPC", b"SGCC", b"FFPC", b"FSPC"]
            .iter()
            .any(|tag| field(fields, *tag).is_some())
        {
            return Err(Unsupported::Revision.into());
        }
        if let Some(data) = field(fields, b"DSID") {
            let structure = field(fields, b"DSSI").ok_or(Damage::MissingRecord)?;
            self.identification = Some(identification(data, structure)?);
        } else if let Some(data) = field(fields, b"DSPM") {
            self.parameters = Some(parameters(data)?);
        } else if let Some(data) = field(fields, b"VRID") {
            self.vectors.push(vector(record, data, fields)?);
        } else if let Some(data) = field(fields, b"FRID") {
            self.objects.push(object(record, data, fields)?);
        }
        Ok(())
    }

    fn build(self) -> Result<Read, Refusal> {
        let missing = Refusal::Damaged {
            record: None,
            damage: Damage::MissingRecord,
        };
        let (Some(identification), Some(parameters)) = (self.identification, self.parameters)
        else {
            return Err(missing);
        };
        check_counts(&identification.counts, &self.vectors, &self.objects)?;
        let spatial = Spatial::new(&self.vectors, &parameters)?;
        let mut warnings = Vec::new();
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
                        record: object.record,
                    }),
                    Some(1) => {}
                    Some(_) => warnings.push(Warning::LinkAmbiguous {
                        record: object.record,
                    }),
                }
            }
            features.push(feature(object, &spatial, &identification, &mut warnings).map_err(at)?);
        }
        let header = Header {
            name: identification.name,
            agency: identification.agency,
            edition: identification.edition,
            update: identification.update,
            issued: identification.issued,
            usage: Value::Given(identification.usage),
            scale: Value::Given(parameters.scale),
            vertical_datum: Value::Given(parameters.vertical_datum),
            sounding_datum: Value::Given(parameters.sounding_datum),
        };
        let cell = Cell::new(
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
                Fault::Open | Fault::Repeated => Damage::Ring,
            },
        })?;
        Ok(Read { cell, warnings })
    }
}

fn check_counts(
    declared: &[u32; 8],
    vectors: &[Vector<'_>],
    objects: &[Object<'_>],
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

fn identification(data: &[u8], structure: &[u8]) -> Result<Identification, Bad> {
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
    if exchange_purpose != 1 {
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

fn parameters(data: &[u8]) -> Result<Parameters, Bad> {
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

fn vector<'a>(record: usize, data: &[u8], fields: &[Field<'a>]) -> Result<Vector<'a>, Bad> {
    let mut data = Subfields(data);
    let own = name(&mut data)?;
    short(data.u16())?; // Version.
    if short(data.u8())? != 1 {
        return Err(Unsupported::Revision.into());
    }
    if ![ISOLATED, CONNECTED, EDGE].contains(&own.0) {
        return Err(Damage::Field.into());
    }
    let mut vector = Vector {
        record,
        name: own,
        points: Vec::new(),
        soundings: Vec::new(),
        ends: Vec::new(),
        attributes: field(fields, b"ATTV"),
    };
    for part in fields {
        let mut data = Subfields(part.data);
        match part.tag {
            b"SG2D" => {
                while !data.is_empty() {
                    vector.points.push((short(data.i32())?, short(data.i32())?));
                }
            }
            b"SG3D" => {
                while !data.is_empty() {
                    let point = (short(data.i32())?, short(data.i32())?, short(data.i32())?);
                    vector.soundings.push(point);
                }
            }
            b"VRPT" => {
                while !data.is_empty() {
                    let node = name(&mut data)?;
                    short(data.bytes(2))?; // Orientation and usage.
                    let topology = short(data.u8())?;
                    short(data.u8())?; // Mask.
                    vector.ends.push((node, topology));
                }
            }
            _ => {}
        }
    }
    Ok(vector)
}

fn object<'a>(record: usize, data: &[u8], fields: &[Field<'a>]) -> Result<Object<'a>, Bad> {
    let mut data = Subfields(data);
    let (kind, number) = name(&mut data)?;
    let primitive = short(data.u8())?;
    short(data.u8())?; // Group.
    let class = short(data.u16())?;
    short(data.u16())?; // Version.
    if short(data.u8())? != 1 {
        return Err(Unsupported::Revision.into());
    }
    if kind != FEATURE || !matches!(primitive, 1..=3 | 255) {
        return Err(Damage::Field.into());
    }
    let mut identifier = Subfields(field(fields, b"FOID").ok_or(Damage::Field)?);
    let id = FeatureId {
        agency: short(identifier.u16())?,
        number: short(identifier.u32())?,
        subdivision: short(identifier.u16())?,
    };
    let mut object = Object {
        record,
        number,
        primitive,
        class,
        id,
        attributes: field(fields, b"ATTF"),
        national: field(fields, b"NATF"),
        links: Vec::new(),
        spatial: Vec::new(),
    };
    for part in fields {
        let mut data = Subfields(part.data);
        match part.tag {
            b"FFPT" => {
                while !data.is_empty() {
                    let target = FeatureId {
                        agency: short(data.u16())?,
                        number: short(data.u32())?,
                        subdivision: short(data.u16())?,
                    };
                    let relation = match short(data.u8())? {
                        1 => Relation::Master,
                        2 => Relation::Slave,
                        3 => Relation::Peer,
                        _ => return Err(Damage::Field.into()),
                    };
                    short(data.text())?; // Comment.
                    object.links.push(Link { target, relation });
                }
            }
            b"FSPT" => {
                while !data.is_empty() {
                    let name = name(&mut data)?;
                    object.spatial.push(Pointer {
                        name,
                        reversed: short(data.u8())? == 2,
                        usage: short(data.u8())?,
                        masked: short(data.u8())? == 1,
                    });
                }
            }
            _ => {}
        }
    }
    Ok(object)
}

/// The attributes of a field, as code and text.
fn pairs(data: &[u8], level: u8) -> Result<Vec<(u16, String)>, Bad> {
    let mut data = Subfields(data);
    let mut pairs = Vec::new();
    while !data.is_empty() {
        let code = short(data.u16())?;
        pairs.push((code, short(data.text_at(level))?));
    }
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
    fn new(vectors: &[Vector<'_>], parameters: &Parameters) -> Result<Self, Refusal> {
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
                .add(vector, parameters)
                .map_err(|bad| refusal(Some(vector.record), bad))?;
        }
        Ok(spatial)
    }

    fn add(&mut self, vector: &Vector<'_>, parameters: &Parameters) -> Result<(), Bad> {
        let position = |latitude: i32, longitude: i32| {
            let latitude = f64::from(latitude) / parameters.coordinate_factor;
            let longitude = f64::from(longitude) / parameters.coordinate_factor;
            // `from_degrees` wraps a longitude, which here would hide a fault.
            if longitude.abs() > 180.0 {
                return Err(Bad::from(Damage::Coordinate));
            }
            Position::from_degrees(latitude, longitude).map_err(|_| Damage::Coordinate.into())
        };
        let quality = quality(vector.attributes)?;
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
                let used = EdgeUse {
                    edge,
                    reversed: pointer.reversed,
                    data_limit: pointer.usage == 3,
                    masked: pointer.masked,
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

fn quality(attributes: Option<&[u8]>) -> Result<Quality, Bad> {
    let mut quality = Quality::default();
    // These are numbers, so text of one byte a character.
    for (code, text) in pairs(attributes.unwrap_or_default(), 1)? {
        match code {
            401 => {
                let mut values = Values::default();
                // Unreadable accuracy is unknown, which is all there is to say of it here.
                let _ = values.set(chart::model::Typed::PositionAccuracy, &text);
                quality.accuracy = values.position_accuracy;
            }
            402 => {
                quality.position = match text.parse() {
                    Ok(code @ 1..=11) => Value::Given(code),
                    _ => Value::Unknown,
                };
            }
            _ => {}
        }
    }
    Ok(quality)
}

fn feature(
    object: &Object<'_>,
    spatial: &Spatial,
    identification: &Identification,
    warnings: &mut Vec<Warning>,
) -> Result<Feature, Bad> {
    let mut values = Values::default();
    let mut attributes = Vec::new();
    let mut seen = Vec::new();
    for (code, text) in pairs(
        object.attributes.unwrap_or_default(),
        identification.attribute_level,
    )? {
        let unread = match codes::typed(code) {
            Some(which) => {
                // Two values for one attribute: neither can be trusted.
                if seen.contains(&which) {
                    return Err(Damage::Field.into());
                }
                seen.push(which);
                if values.set(which, &text).is_ok() {
                    continue;
                }
                true
            }
            None => false,
        };
        if unread {
            warnings.push(Warning::Unreadable {
                record: object.record,
                attribute: code,
            });
        }
        attributes.push(Attribute {
            code: Code::Number(code),
            text,
            national: false,
        });
    }
    for (code, text) in pairs(
        object.national.unwrap_or_default(),
        identification.national_level,
    )? {
        attributes.push(Attribute {
            code: Code::Number(code),
            text,
            national: true,
        });
    }
    Ok(Feature {
        id: object.id,
        class: codes::class(object.class),
        source: Code::Number(object.class),
        geometry: spatial.geometry(object.primitive, &object.spatial)?,
        values,
        attributes,
        links: object.links.clone(),
    })
}
