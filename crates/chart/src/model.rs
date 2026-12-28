//! The chart feature model (SPEC-0185). A reader fills it; the store, the route check and the router
//! are built on it.
//!
//! A cell holds each node and edge once, and the geometry of its features refers to them, so that a
//! boundary shared by many features is not copied.

mod class;
mod values;

#[cfg(test)]
mod tests;

use std::collections::HashSet;

use geodesy::Position;

pub use class::{Class, Group};
pub use values::{Typed, Unreadable, Value, Values};

/// The code of a class or attribute in its source: a number (S-57) or a name (S-101).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Code {
    /// A numeric code.
    Number(u16),
    /// A named code.
    Name(Box<str>),
}

/// An attribute as it was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attribute {
    /// Which attribute.
    pub code: Code,
    /// Its text; empty means written without a value.
    pub text: String,
    /// Whether it is in the national language.
    pub national: bool,
}

/// The producer's identifier of a feature. It is **not a key**: cells repeat it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FeatureId {
    /// The producing agency.
    pub agency: u16,
    /// The feature's number.
    pub number: u32,
    /// Its subdivision.
    pub subdivision: u16,
}

/// How one feature is related to another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relation {
    /// The other is the master.
    Master,
    /// The other is a slave.
    Slave,
    /// The two are peers.
    Peer,
}

/// A link to another feature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Link {
    /// The identifier of the other, which may be of no feature here, or of more than one.
    pub target: FeatureId,
    /// The relationship.
    pub relation: Relation,
}

/// How good the position of a node or edge is.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Quality {
    /// Quality of position (QUAPOS).
    pub position: Value<u8>,
    /// Accuracy of position, metres (POSACC).
    pub accuracy: Value<f64>,
}

/// A point that edges start and end at, or that a point feature stands on.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// Where it is, WGS84.
    pub position: Position,
    /// How good that is.
    pub quality: Quality,
}

/// One sounding.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sounding {
    /// Where, WGS84.
    pub position: Position,
    /// Metres below the sounding datum; negative dries.
    pub depth: f64,
}

/// The soundings of one source record.
#[derive(Debug, Clone, PartialEq)]
pub struct SoundingGroup {
    /// The soundings.
    pub soundings: Vec<Sounding>,
    /// How good their positions are.
    pub quality: Quality,
}

/// A line between two nodes.
#[derive(Debug, Clone, PartialEq)]
pub struct Edge {
    /// The node it starts at, as an index of [`Cell::nodes`].
    pub start: usize,
    /// The node it ends at.
    pub end: usize,
    /// The positions between the two nodes, from start to end.
    pub between: Vec<Position>,
    /// How good they are.
    pub quality: Quality,
}

/// An edge as one feature uses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EdgeUse {
    /// The edge, as an index of [`Cell::edges`].
    pub edge: usize,
    /// Whether it runs from its end to its start.
    pub reversed: bool,
    /// Whether it lies on the limit of the data.
    pub data_limit: bool,
    /// Whether the producer masked it from being drawn.
    pub masked: bool,
}

/// Where a feature is.
#[derive(Debug, Clone, PartialEq)]
pub enum Geometry {
    /// Nowhere: a collection.
    None,
    /// At a node, as an index of [`Cell::nodes`].
    Point(usize),
    /// Soundings, as indexes of [`Cell::sounding_groups`].
    Soundings(Vec<usize>),
    /// Lines, each a run of edges.
    Lines(Vec<Vec<EdgeUse>>),
    /// An area: one outer ring and its holes, each a closed run of edges.
    Area {
        /// The outer ring.
        outer: Vec<EdgeUse>,
        /// The holes.
        holes: Vec<Vec<EdgeUse>>,
    },
}

/// One charted thing.
#[derive(Debug, Clone, PartialEq)]
pub struct Feature {
    /// The producer's identifier.
    pub id: FeatureId,
    /// What it is.
    pub class: Class,
    /// Its class as the source wrote it.
    pub source: Code,
    /// Where it is.
    pub geometry: Geometry,
    /// Its typed values.
    pub values: Values,
    /// Every other attribute, as written.
    pub attributes: Vec<Attribute>,
    /// Its links to other features.
    pub links: Vec<Link>,
}

/// Why a cell does not hold every update it was given (SPEC-0186).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Staleness {
    /// The next update is not there.
    Missing,
    /// The next update given is not the next number.
    Sequence,
    /// The next update does not match its checksum.
    Checksum,
    /// The next update is damaged, or would damage the cell.
    Damaged,
    /// The next update is for another cell or another edition.
    OtherCell,
    /// A new edition of the cell has been published.
    NewEdition,
}

/// A cell that is older than the updates published for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Behind {
    /// The number of the first update it does not hold.
    pub next: u32,
    /// Why it does not.
    pub why: Staleness,
}

/// What a cell says of itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    /// The cell's name.
    pub name: String,
    /// The producing agency.
    pub agency: u16,
    /// The edition number.
    pub edition: u32,
    /// The number of the last update in the data; 0 is the base cell.
    pub update: u32,
    /// The issue date as year, month and day.
    pub issued: (u16, u8, u8),
    /// Set when the cell lacks an update it was given. Such a cell is not current.
    pub behind: Option<Behind>,
    /// The intended usage (navigational purpose), 1 to 6.
    pub usage: Value<u8>,
    /// The compilation scale's denominator.
    pub scale: Value<u32>,
    /// The datum of heights, as a `VERDAT` code.
    pub vertical_datum: Value<u8>,
    /// The datum of depths, as a `VERDAT` code.
    pub sounding_datum: Value<u8>,
}

/// Why the parts do not make a cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// A node, edge or sounding group that is not there.
    Missing,
    /// Edges of a line or ring that do not meet at the same node, or a ring that does not close.
    Open,
    /// One feature uses an edge or a sounding group twice.
    Repeated,
}

/// The parts do not make a cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BadGeometry {
    /// The feature at fault, or `None` for an edge.
    pub feature: Option<usize>,
    /// What is wrong.
    pub fault: Fault,
}

/// The content of a chart cell. All its indexes are of things it holds.
#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    header: Header,
    nodes: Vec<Node>,
    edges: Vec<Edge>,
    sounding_groups: Vec<SoundingGroup>,
    features: Vec<Feature>,
}

impl Cell {
    /// A cell of these parts, if every index is of a part that is there, every line is connected,
    /// every ring closes and no feature uses a part twice. Edges are connected by naming the same
    /// node, not by equal positions.
    pub fn new(
        header: Header,
        nodes: Vec<Node>,
        edges: Vec<Edge>,
        sounding_groups: Vec<SoundingGroup>,
        features: Vec<Feature>,
    ) -> Result<Self, BadGeometry> {
        let cell = Self {
            header,
            nodes,
            edges,
            sounding_groups,
            features,
        };
        let nodes = cell.nodes.len();
        if cell
            .edges
            .iter()
            .any(|e| e.start >= nodes || e.end >= nodes)
        {
            return Err(BadGeometry {
                feature: None,
                fault: Fault::Missing,
            });
        }
        for (index, feature) in cell.features.iter().enumerate() {
            let at = |fault| BadGeometry {
                feature: Some(index),
                fault,
            };
            cell.check(&feature.geometry).map_err(at)?;
            if repeats(&feature.geometry) {
                return Err(at(Fault::Repeated));
            }
        }
        Ok(cell)
    }

    fn check(&self, geometry: &Geometry) -> Result<(), Fault> {
        match geometry {
            Geometry::None => Ok(()),
            Geometry::Point(node) => self.nodes.get(*node).map(|_| ()).ok_or(Fault::Missing),
            Geometry::Soundings(groups) => {
                if groups.iter().all(|&g| g < self.sounding_groups.len()) {
                    Ok(())
                } else {
                    Err(Fault::Missing)
                }
            }
            Geometry::Lines(lines) => lines
                .iter()
                .try_for_each(|line| self.ends(line).map(|_| ())),
            Geometry::Area { outer, holes } => {
                std::iter::once(outer).chain(holes).try_for_each(|ring| {
                    let (first, last) = self.ends(ring)?;
                    if first == last {
                        Ok(())
                    } else {
                        Err(Fault::Open)
                    }
                })
            }
        }
    }

    /// The first and last node of a run of edges, each of which starts where the one before ended.
    fn ends(&self, run: &[EdgeUse]) -> Result<(usize, usize), Fault> {
        let mut ends = None;
        for used in run {
            let edge = self.edges.get(used.edge).ok_or(Fault::Missing)?;
            let (from, to) = if used.reversed {
                (edge.end, edge.start)
            } else {
                (edge.start, edge.end)
            };
            ends = match ends {
                None => Some((from, to)),
                Some((first, last)) if last == from => Some((first, to)),
                Some(_) => return Err(Fault::Open),
            };
        }
        ends.ok_or(Fault::Open)
    }

    /// What the cell says of itself.
    #[must_use]
    pub fn header(&self) -> &Header {
        &self.header
    }

    /// Its nodes.
    #[must_use]
    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    /// Its edges.
    #[must_use]
    pub fn edges(&self) -> &[Edge] {
        &self.edges
    }

    /// Its soundings.
    #[must_use]
    pub fn sounding_groups(&self) -> &[SoundingGroup] {
        &self.sounding_groups
    }

    /// Its features, in the order of the source.
    #[must_use]
    pub fn features(&self) -> &[Feature] {
        &self.features
    }

    /// Every feature with this identifier.
    pub fn features_with_id(&self, id: FeatureId) -> impl Iterator<Item = &Feature> {
        self.features.iter().filter(move |feature| feature.id == id)
    }

    /// The positions along a run of edges, each node between two edges given once. A closed ring
    /// ends where it starts. An edge that the cell does not hold is left out.
    #[must_use]
    pub fn positions(&self, run: &[EdgeUse]) -> Vec<Position> {
        let mut positions = Vec::new();
        let mut at = None;
        for used in run {
            let Some(edge) = self.edges.get(used.edge) else {
                continue;
            };
            let (from, to) = if used.reversed {
                (edge.end, edge.start)
            } else {
                (edge.start, edge.end)
            };
            if at != Some(from) {
                positions.extend(self.nodes.get(from).map(|node| node.position));
            }
            if used.reversed {
                positions.extend(edge.between.iter().rev().copied());
            } else {
                positions.extend_from_slice(&edge.between);
            }
            positions.extend(self.nodes.get(to).map(|node| node.position));
            at = Some(to);
        }
        positions
    }
}

/// Whether the geometry names an edge or sounding group twice.
fn repeats(geometry: &Geometry) -> bool {
    let mut seen = HashSet::new();
    match geometry {
        Geometry::None | Geometry::Point(_) => false,
        Geometry::Soundings(groups) => !groups.iter().all(|&group| seen.insert(group)),
        Geometry::Lines(lines) => !lines.iter().flatten().all(|used| seen.insert(used.edge)),
        Geometry::Area { outer, holes } => !outer
            .iter()
            .chain(holes.iter().flatten())
            .all(|used| seen.insert(used.edge)),
    }
}
