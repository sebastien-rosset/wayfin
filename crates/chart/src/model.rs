//! The chart feature model (SPEC-0185). A reader fills it; the store, the route check and the router
//! are built on it.
//!
//! A cell holds each node and edge once, and the geometry of its features refers to them, so that a
//! boundary shared by many features is not copied.

mod values;

#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};

use geodesy::Position;

pub use engine_api::{
    ChartBehind as Behind, ChartCell as Header, ChartClass as Class, ChartGroup as Group,
    ChartSigning as Signing, ChartStaleness as Staleness, ChartValue as Value,
    ChartValues as Values,
};
pub use values::{SetValue, Typed, Unreadable};

/// The code of a class or attribute in its source: a number (S-57) or a name (S-101).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Code {
    /// A numeric code.
    Number(u16),
    /// A named code.
    Name(Box<str>),
}

/// An attribute.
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

/// The association of a structure with what stands on it, and the roles in it.
pub const STRUCTURE_EQUIPMENT: &str = "StructureEquipment";
/// The role of what stands on a structure.
pub const THE_EQUIPMENT: &str = "theEquipment";
/// The role of what carries equipment.
pub const THE_STRUCTURE: &str = "theStructure";

/// The name of an S-57 sector light whose sectors another feature charts (SPEC-0312).
pub const MERGED_LIGHT: &str = "MergedLightSector";

/// A link to another feature, in the terms of S-101 (SPEC-0301).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// The identifier of the other, which may be of no feature here, or of more than one.
    pub target: FeatureId,
    /// The name of the association; none for a peer link of S-57, which does not say.
    pub association: Option<Box<str>>,
    /// The role of the other in it, where it is said.
    pub role: Option<Box<str>>,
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
    /// Its S-101 feature type, or the source's own name for it where S-101 has none (SPEC-0202).
    pub name: Box<str>,
    /// Where it is.
    pub geometry: Geometry,
    /// Its typed values.
    pub values: Values,
    /// Every other attribute, under its S-101 name (SPEC-0202).
    pub attributes: Vec<Attribute>,
    /// Every attribute as an S-57 cell wrote it, under its number. Empty for an S-101 cell, whose
    /// attributes are written so.
    pub written: Vec<Attribute>,
    /// Its links to other features.
    pub links: Vec<Link>,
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

    /// Keeps whether who signed the data it was read from was established.
    pub fn set_signing(&mut self, signing: Signing) {
        self.header.signing = signing;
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

    /// Adds attributes to the feature at this index, if there is one. The geometry is as it was.
    pub fn add_attributes(&mut self, feature: usize, attributes: Vec<Attribute>) {
        if let Some(feature) = self.features.get_mut(feature) {
            feature.attributes.extend(attributes);
        }
    }

    /// For each feature, the depth taken for it if it is a dredged area that charts none
    /// (SPEC-0204): the shallowest of the depth areas and dredged areas of charted depth that
    /// share an edge with it.
    #[must_use]
    pub fn depths_taken(&self) -> Vec<Option<f64>> {
        self.shallowest_beside(&[Class::DepthArea, Class::DredgedArea], |values| {
            !matches!(values.depth_from, Value::Given(_))
        })
    }

    /// For each feature, the shallowest of the depth areas that share an edge with it, if it is
    /// a dredged area (SPEC-0204).
    #[must_use]
    pub fn water_beside(&self) -> Vec<Option<f64>> {
        self.shallowest_beside(&[Class::DepthArea], |_| true)
    }

    /// For each dredged area that is `wanted`, the least charted depth of the areas of the
    /// classes that share an edge with it.
    fn shallowest_beside(
        &self,
        classes: &[Class],
        wanted: impl Fn(&Values) -> bool,
    ) -> Vec<Option<f64>> {
        let edges = |geometry: &Geometry| -> Vec<usize> {
            match geometry {
                Geometry::Area { outer, holes } => std::iter::once(outer)
                    .chain(holes)
                    .flatten()
                    .map(|used| used.edge)
                    .collect(),
                _ => Vec::new(),
            }
        };
        let mut charted: HashMap<usize, f64> = HashMap::new();
        for feature in &self.features {
            let Value::Given(depth) = feature.values.depth_from else {
                continue;
            };
            if !classes.contains(&feature.class) {
                continue;
            }
            for edge in edges(&feature.geometry) {
                charted
                    .entry(edge)
                    .and_modify(|least| *least = least.min(depth))
                    .or_insert(depth);
            }
        }
        self.features
            .iter()
            .map(|feature| {
                if feature.class != Class::DredgedArea || !wanted(&feature.values) {
                    return None;
                }
                edges(&feature.geometry)
                    .iter()
                    .filter_map(|edge| charted.get(edge).copied())
                    .min_by(f64::total_cmp)
            })
            .collect()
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
