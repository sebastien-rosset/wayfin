//! What the router searches and tests against, built from the features of a passage area
//! (SPEC-0195). Nothing is stored (ADR-0020).

mod flat;
mod hazards;
mod mesh;

#[cfg(test)]
mod tests;

use engine_api::{Area, ChartValue};
use geodesy::Position;

use crate::model::{Class, Header};
use crate::pieces::Shape;
use crate::query::{Stored, marks};

use flat::{Flat, Xy};
pub use hazards::Hazard;
pub use mesh::{Triangle, Water};

/// The widest area, in degrees of latitude and of longitude.
pub const MAX_SPAN_DEGREES: f64 = 3.0;

/// The most positions of boundary of an area.
pub const MAX_POSITIONS: usize = 6_000_000;

/// The farthest apart that two marks make a gate, in metres.
const GATE: f64 = 300.0;

/// How near land a place is that is constrained water, in metres.
const CONSTRAINED: f64 = 500.0;

/// Why no index was built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// The area is not one, or is wider than [`MAX_SPAN_DEGREES`].
    Area,
    /// There are more than [`MAX_POSITIONS`] positions of boundary.
    TooMuch,
}

/// Two lateral marks of opposite sides that face each other.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gate {
    /// The port-hand mark.
    pub port: Position,
    /// The starboard-hand mark.
    pub starboard: Position,
}

/// An edge where constrained water opens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Portal {
    /// The triangle on the constrained side.
    pub from: usize,
    /// The triangle on the open side.
    pub to: usize,
}

/// The index of one passage area.
#[derive(Debug)]
pub struct Index {
    flat: Flat,
    hazards: hazards::Hazards,
    triangles: Vec<Triangle>,
    gates: Vec<Gate>,
    portals: Vec<Portal>,
    /// Where the charts state the quality of their data, with the cell and the zone.
    zones: Vec<(String, u8, hazards::Ring)>,
    /// The dredged areas, with the cell of each and the shallowest water beside it.
    dredged: Vec<(String, Option<f64>, hazards::Ring)>,
    detail: hazards::Detail,
}

/// The zone of confidence where none is stated: unassessed.
const UNASSESSED: u8 = 6;

/// How far from a place the zone of confidence is asked for, east and north, in metres.
const BESIDE: f64 = 1.0;

impl Index {
    /// The index of the area. `features` are those with a piece whose box meets it, and `cells`
    /// the headers of their cells.
    ///
    /// # Errors
    ///
    /// The area is too wide or not one, or has too much boundary.
    pub fn build(area: &Area, features: &[Stored<'_>], cells: &[Header]) -> Result<Self, Refused> {
        let flat = Flat::over(area).ok_or(Refused::Area)?;
        let positions: usize = features
            .iter()
            .flat_map(|f| f.pieces)
            .map(|piece| match &piece.shape {
                Shape::Point(_) => 1,
                Shape::Soundings(soundings) => soundings.len(),
                Shape::Line(line) => line.len(),
                Shape::Area(rings) => rings.iter().map(Vec::len).sum(),
            })
            .sum();
        if positions > MAX_POSITIONS {
            return Err(Refused::TooMuch);
        }
        let detail = hazards::Detail::new(&flat, features, cells);
        let mut hazards = hazards::Hazards::build(&flat, features, &detail);
        let triangles = mesh::build(&flat, area, features, &detail).ok_or(Refused::TooMuch)?;
        hazards.unknown_water(&flat, &triangles);
        let gates = gates(&flat, features, &detail);
        let portals = portals(&flat, &hazards, &triangles);
        let zones = features
            .iter()
            .filter(|f| f.class == Class::DataQuality)
            .flat_map(|f| {
                let zone = match f.record.values.zone_of_confidence {
                    ChartValue::Given(zone) => zone,
                    ChartValue::Absent | ChartValue::Unknown => UNASSESSED,
                };
                f.pieces.iter().filter_map(move |piece| match &piece.shape {
                    Shape::Area(rings) => Some((f.cell.to_owned(), zone, rings.as_slice())),
                    _ => None,
                })
            })
            .map(|(cell, zone, rings)| (cell, zone, hazards::Ring::new(&flat, rings)))
            .collect();
        let dredged = features
            .iter()
            .filter(|f| f.class == Class::DredgedArea)
            .flat_map(|f| {
                f.pieces.iter().filter_map(|piece| match &piece.shape {
                    Shape::Area(rings) => {
                        let beside = match f.record.values.depth_beside {
                            ChartValue::Given(depth) => Some(depth),
                            ChartValue::Absent | ChartValue::Unknown => None,
                        };
                        Some((f.cell.to_owned(), beside, hazards::Ring::new(&flat, rings)))
                    }
                    _ => None,
                })
            })
            .collect();
        Ok(Self {
            dredged,
            zones,
            detail,
            flat,
            hazards,
            triangles,
            gates,
            portals,
        })
    }

    /// The distance from the straight leg to the nearest hazard of the kind, if within `within`
    /// metres: never more than the true one.
    #[must_use]
    pub fn distance(
        &self,
        from: Position,
        to: Position,
        hazard: Hazard,
        within: f64,
    ) -> Option<f64> {
        self.hazards
            .distance(self.flat.xy(from), self.flat.xy(to), hazard, within)
    }

    /// Whether what the cell says of the place counts, apart from dangers: no more detailed cell
    /// covers it.
    #[must_use]
    pub fn decides(&self, cell: &str, at: Position) -> bool {
        self.detail.decides(cell, self.flat.xy(at))
    }

    /// The worst zone of confidence (CATZOC) that the cells which decide at the place state
    /// there; unassessed (6) where none does.
    ///
    /// A place is often on the edge between two cells, where neither holds it, so the four places
    /// a metre from it on the diagonals are asked.
    #[must_use]
    pub fn zone(&self, at: Position) -> u8 {
        let Xy { x, y } = self.flat.xy(at);
        [
            (-BESIDE, -BESIDE),
            (-BESIDE, BESIDE),
            (BESIDE, -BESIDE),
            (BESIDE, BESIDE),
        ]
        .into_iter()
        .map(|(east, north)| {
            let at = Xy {
                x: x + east,
                y: y + north,
            };
            self.zones
                .iter()
                .filter(|(cell, _, ring)| ring.holds(at) && self.detail.decides(cell, at))
                .map(|&(_, zone, _)| zone)
                .max()
                .unwrap_or(UNASSESSED)
        })
        .max()
        .unwrap_or(UNASSESSED)
    }

    /// Whether the area holds a dredged area with water beside it shallower than `below`.
    #[must_use]
    pub fn has_dredged(&self, below: f64) -> bool {
        self.dredged
            .iter()
            .any(|(_, beside, _)| beside.is_some_and(|depth| depth < below))
    }

    /// How many metres of the straight leg are not inside a dredged area whose water beside it
    /// is shallower than `below` (SPEC-0204). A place is inside where it and the places `beside`
    /// metres to each side of the leg are in such areas of cells that decide there.
    #[must_use]
    pub fn outside_dredged(&self, from: Position, to: Position, beside: f64, below: f64) -> f64 {
        let (a, b) = (self.flat.xy(from), self.flat.xy(to));
        let (east, north) = (b.x - a.x, b.y - a.y);
        let length = east.hypot(north);
        if length <= 0.0 {
            return 0.0;
        }
        let near: Vec<_> = self
            .dredged
            .iter()
            .filter(|(_, water, ring)| {
                water.is_some_and(|depth| depth < below) && ring.meets(a, b, beside)
            })
            .collect();
        if near.is_empty() {
            return length;
        }
        // The leg and the two lines beside it.
        let lines = [-beside, 0.0, beside].map(|off| {
            let (x, y) = (-north / length * off, east / length * off);
            let moved = |at: Xy| Xy {
                x: at.x + x,
                y: at.y + y,
            };
            (moved(a), moved(b))
        });
        let mut cuts = vec![0.0, 1.0];
        for (_, _, ring) in &near {
            for (start, end) in lines {
                ring.crossings(start, end, &mut cuts);
            }
        }
        cuts.sort_by(f64::total_cmp);
        let held = |at: Xy| {
            near.iter()
                .any(|(cell, _, ring)| ring.holds(at) && self.detail.decides(cell, at))
        };
        cuts.windows(2)
            .filter_map(|pair| match pair {
                &[from, to] if to > from => Some((f64::midpoint(from, to), to - from)),
                _ => None,
            })
            .filter(|&(middle, _)| {
                !lines
                    .iter()
                    .all(|&(start, end)| held(crate::plane::between(start, end, middle)))
            })
            .map(|(_, part)| part * length)
            .sum()
    }

    /// The triangles of the mesh.
    #[must_use]
    pub fn triangles(&self) -> &[Triangle] {
        &self.triangles
    }

    /// The gates between lateral marks.
    #[must_use]
    pub fn gates(&self) -> &[Gate] {
        &self.gates
    }

    /// Where constrained water opens.
    #[must_use]
    pub fn portals(&self) -> &[Portal] {
        &self.portals
    }
}

fn gates(flat: &Flat, features: &[Stored<'_>], detail: &hazards::Detail) -> Vec<Gate> {
    // Each lateral mark with whether it is a port-hand one (CATLAM 1 and 3).
    let lateral: Vec<(bool, Position, Xy)> = features
        .iter()
        .filter(|f| matches!(f.class, Class::LateralBuoy | Class::LateralBeacon))
        .filter_map(|f| {
            let ChartValue::Given(category) = marks(&f.record.attributes).lateral else {
                return None;
            };
            let port = match category {
                1 | 3 => true,
                2 | 4 => false,
                _ => return None,
            };
            let at = f.pieces.iter().find_map(|piece| match piece.shape {
                Shape::Point(at) => Some(at),
                _ => None,
            })?;
            let position = flat::position(at)?;
            let xy = flat.xy(position);
            detail.decides(f.cell, xy).then_some((port, position, xy))
        })
        .collect();
    let nearest = |of: &(bool, Position, Xy)| {
        lateral
            .iter()
            .enumerate()
            .filter(|(_, other)| other.0 != of.0)
            .map(|(i, other)| ((other.2.x - of.2.x).hypot(other.2.y - of.2.y), i))
            .filter(|&(distance, _)| distance <= GATE)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, i)| i)
    };
    lateral
        .iter()
        .enumerate()
        .filter(|(_, mark)| mark.0)
        .filter_map(|(i, port)| {
            let other = lateral.get(nearest(port)?)?;
            (nearest(other) == Some(i)).then_some(Gate {
                port: port.1,
                starboard: other.1,
            })
        })
        .collect()
}

fn portals(flat: &Flat, hazards: &hazards::Hazards, triangles: &[Triangle]) -> Vec<Portal> {
    let navigable = |t: &Triangle| matches!(t.water, Water::Depth(depth) if depth > 0.0);
    // Whether land or drying ground is near the middle of the triangle.
    let land = [Hazard::Land, Hazard::Shallow { required: 0.001 }];
    let mut nearby = hazards.nearby(&land, CONSTRAINED);
    let constrained: Vec<bool> = triangles
        .iter()
        .map(|t| navigable(t) && nearby.near(flat.xy(t.middle())))
        .collect();
    let mut found = Vec::new();
    for (from, triangle) in triangles.iter().enumerate() {
        if constrained.get(from) != Some(&true) {
            continue;
        }
        for &to in triangle.neighbours.iter().flatten() {
            if constrained.get(to) == Some(&false) && triangles.get(to).is_some_and(navigable) {
                found.push(Portal { from, to });
            }
        }
    }
    found
}
