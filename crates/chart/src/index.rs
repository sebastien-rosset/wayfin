//! What the router searches and tests against, built from the features of a passage area
//! (SPEC-0195). Nothing is stored (ADR-0020).

mod flat;
mod hazards;
mod mesh;

#[cfg(test)]
mod tests;

use std::collections::HashMap;

use engine_api::{Area, ChartValue};
use geodesy::Position;

use crate::model::{Class, Header};
use crate::pieces::{Point, Shape};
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

/// How near the box of a dredged area that of a depth area comes for it to be one of its banks,
/// in metres.
const BANK: f64 = 500.0;

/// The side of a square in which the banks near it are listed, in metres.
const BANK_SQUARE: f64 = 2000.0;

fn bank_square(metres: f64) -> i64 {
    metres.div_euclid(BANK_SQUARE) as i64
}

/// Why no index was built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// The area is not one, or is wider than [`MAX_SPAN_DEGREES`].
    Area,
    /// There are more than [`MAX_POSITIONS`] positions of boundary.
    TooMuch,
    /// The caller gave up on it.
    Halted,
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
    /// The depth areas near a dredged area, with the cell and the depth of each.
    banks: Vec<(String, f64, hazards::Ring)>,
    /// The banks whose box meets each square, as places in `banks`.
    banked: HashMap<(i64, i64), Vec<usize>>,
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
        Self::build_within(area, features, cells, &|| false)
    }

    /// [`Index::build`], given up when `halted` says so: it is asked between the parts of the work.
    ///
    /// # Errors
    ///
    /// As [`Index::build`], and [`Refused::Halted`].
    pub fn build_within(
        area: &Area,
        features: &[Stored<'_>],
        cells: &[Header],
        halted: &dyn Fn() -> bool,
    ) -> Result<Self, Refused> {
        let go_on = || {
            if halted() {
                Err(Refused::Halted)
            } else {
                Ok(())
            }
        };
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
        go_on()?;
        let detail = hazards::Detail::new(&flat, features, cells);
        go_on()?;
        let mut hazards = hazards::Hazards::build(&flat, features, &detail);
        go_on()?;
        let triangles = mesh::build(&flat, area, features, &detail, halted);
        go_on()?;
        let triangles = triangles.ok_or(Refused::TooMuch)?;
        hazards.unknown_water(&flat, &triangles);
        go_on()?;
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
        let dredged: Vec<_> = features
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
        // Where a depth area must reach to be a bank: most do not, and no ring is made of them.
        let reaches: Vec<[f64; 4]> = dredged
            .iter()
            .map(|(.., channel)| {
                let [west, east, south, north] = channel.bounds();
                [west - BANK, east + BANK, south - BANK, north + BANK]
            })
            .collect();
        let near_a_channel = |rings: &[Vec<Point>]| {
            let mut places = rings.iter().flatten().map(|&at| flat.stored(at));
            let Some(first) = places.next() else {
                return false;
            };
            let [west, east, south, north] = places.fold(
                [first.x, first.x, first.y, first.y],
                |[west, east, south, north], at| {
                    [
                        west.min(at.x),
                        east.max(at.x),
                        south.min(at.y),
                        north.max(at.y),
                    ]
                },
            );
            reaches
                .iter()
                .any(|&[w, e, s, n]| west <= e && east >= w && south <= n && north >= s)
        };
        let banks: Vec<_> = features
            .iter()
            .filter(|f| f.class == Class::DepthArea)
            .filter_map(|f| match f.record.values.depth_from {
                ChartValue::Given(depth) => Some((f, depth)),
                ChartValue::Absent | ChartValue::Unknown => None,
            })
            .flat_map(|(f, depth)| {
                f.pieces.iter().filter_map(move |piece| match &piece.shape {
                    Shape::Area(rings) => Some((f.cell, depth, rings)),
                    _ => None,
                })
            })
            .filter(|(.., rings)| near_a_channel(rings))
            .map(|(cell, depth, rings)| (cell.to_owned(), depth, hazards::Ring::new(&flat, rings)))
            .collect();
        let mut banked: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        for (place, (.., ring)) in banks.iter().enumerate() {
            let [west, east, south, north] = ring.bounds();
            for x in bank_square(west)..=bank_square(east) {
                for y in bank_square(south)..=bank_square(north) {
                    banked.entry((x, y)).or_default().push(place);
                }
            }
        }
        Ok(Self {
            banked,
            banks,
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

    /// How many metres of the straight leg are over shallow water beside the channels: water of a
    /// depth area charted shallower than `below`, outside every dredged area whose water beside it
    /// is that shallow (SPEC-0204). Open water counts nothing. A place of the leg is over such
    /// water where it, or one of the places `beside` metres to each side of the leg, is.
    #[must_use]
    pub fn outside_dredged(&self, from: Position, to: Position, beside: f64, below: f64) -> f64 {
        let (a, b) = (self.flat.xy(from), self.flat.xy(to));
        let channels: Vec<_> = self
            .dredged
            .iter()
            .filter(|(_, water, ring)| {
                water.is_some_and(|depth| depth < below) && ring.meets(a, b, beside)
            })
            .collect();
        let banks: Vec<_> = self
            .banks_near(a, b, beside)
            .into_iter()
            .filter(|(_, depth, ring)| *depth < below && ring.meets(a, b, beside))
            .collect();
        let (east, north) = (b.x - a.x, b.y - a.y);
        let length = east.hypot(north);
        if banks.is_empty() || length <= 0.0 {
            return 0.0;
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
        let rings = banks.iter().map(|(.., ring)| ring);
        for ring in rings.chain(channels.iter().map(|(.., ring)| ring)) {
            for (start, end) in lines {
                ring.crossings(start, end, &mut cuts);
            }
        }
        cuts.sort_by(f64::total_cmp);
        let over_a_bank = |at: Xy| {
            let holds =
                |cell: &str, ring: &hazards::Ring| ring.holds(at) && self.detail.decides(cell, at);
            banks.iter().any(|(cell, _, ring)| holds(cell, ring))
                && !channels.iter().any(|(cell, _, ring)| holds(cell, ring))
        };
        cuts.windows(2)
            .filter_map(|pair| match pair {
                &[from, to] if to > from => Some((f64::midpoint(from, to), to - from)),
                _ => None,
            })
            .filter(|&(middle, _)| {
                lines
                    .iter()
                    .any(|&(start, end)| over_a_bank(crate::plane::between(start, end, middle)))
            })
            .map(|(_, part)| part * length)
            .sum()
    }

    /// The banks listed in a square that the box of the leg, grown by `by`, meets.
    fn banks_near(&self, a: Xy, b: Xy, by: f64) -> Vec<&(String, f64, hazards::Ring)> {
        let mut places = Vec::new();
        for x in bank_square(a.x.min(b.x) - by)..=bank_square(a.x.max(b.x) + by) {
            for y in bank_square(a.y.min(b.y) - by)..=bank_square(a.y.max(b.y) + by) {
                places.extend(self.banked.get(&(x, y)).into_iter().flatten().copied());
            }
        }
        places.sort_unstable();
        places.dedup();
        places
            .into_iter()
            .filter_map(|place| self.banks.get(place))
            .collect()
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
        for to in triangle.neighbours.iter().flatten().map(|&to| to as usize) {
            if constrained.get(to) == Some(&false) && triangles.get(to).is_some_and(navigable) {
                found.push(Portal { from, to });
            }
        }
    }
    found
}
