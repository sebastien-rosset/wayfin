//! The shape of the areas that a mobile aid to navigation marks (SPEC-0184): a pure function of the
//! parts it sent, so that every client computes the same.

use geodesy::{Angle, Distance, Position, geodesic};

use crate::{AidLine, Extent, ExtentPart};

/// Which kind of part a shape is from, so that a structure is not taken for a marked area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AidAreaPart {
    /// The structure of the aid.
    Structure,
    /// The circle a floating aid swings in.
    SwingCircle,
    /// A marked circle.
    Circle,
    /// Polygon corners.
    Polygon,
    /// A line from a position.
    LineFromPosition,
    /// A line through a position.
    LineThroughPosition,
    /// A line and the side of a sector.
    Sector,
    /// A line and the side of a quadrilateral.
    Quadrilateral,
    /// A side of a sector or of a quadrilateral whose other line is not held.
    Side,
}

/// A shape on the WGS84 ellipsoid.
#[derive(Debug, Clone, PartialEq)]
pub enum AidShape {
    /// A circle.
    Circle {
        /// Its centre.
        centre: Position,
        /// Its radius in metres.
        radius: f64,
    },
    /// A closed area: the points in order, and back to the first.
    Ring {
        /// The corners.
        points: Vec<Position>,
    },
    /// A line that closes nothing.
    Line {
        /// The points in order.
        points: Vec<Position>,
        /// Whether all of it is held; an incomplete one is part of something larger.
        complete: bool,
    },
    /// A sector, swept clockwise from one bearing to the other.
    Sector {
        /// Its centre.
        centre: Position,
        /// Its radius in metres.
        radius: f64,
        /// The bearing from true north where it starts.
        from: Angle,
        /// The bearing where it ends.
        to: Angle,
    },
}

/// A shape and the kind of part it is from.
#[derive(Debug, Clone, PartialEq)]
pub struct AidArea {
    /// The kind of part.
    pub part: AidAreaPart,
    /// The shape.
    pub shape: AidShape,
}

/// A line that has all it needs to be drawn.
#[derive(Clone, Copy)]
struct Edge {
    at: Position,
    bearing: Angle,
    length: f64,
}

fn finite(value: Option<f64>) -> Option<f64> {
    value.filter(|v| v.is_finite() && *v >= 0.0)
}

fn end_of(from: Position, bearing: Angle, metres: f64) -> Option<Position> {
    geodesic::direct(from, bearing, Distance::from_metres(metres))
        .ok()
        .map(|reached| reached.end)
}

/// The two ends of a line: from its position, or around it.
fn ends(edge: Edge, centred: bool) -> Option<[Position; 2]> {
    if centred {
        let half = edge.length / 2.0;
        Some([
            end_of(edge.at, edge.bearing, -half)?,
            end_of(edge.at, edge.bearing, half)?,
        ])
    } else {
        Some([edge.at, end_of(edge.at, edge.bearing, edge.length)?])
    }
}

fn line(part: AidAreaPart, edge: Edge, centred: bool) -> Option<AidArea> {
    let points = ends(edge, centred)?.to_vec();
    Some(AidArea {
        part,
        shape: AidShape::Line {
            points,
            complete: true,
        },
    })
}

/// The four ends in the order of their bearing from their middle, so that the sides do not cross.
fn quadrilateral(through: Edge, side: Edge) -> Option<AidArea> {
    let mut points: Vec<Position> = ends(through, true)?.into_iter().collect();
    points.extend(ends(side, true)?);
    let middle = through.at;
    points.sort_by(|a, b| {
        let bearing = |p: &Position| geodesic::inverse(middle, *p).initial_azimuth.radians();
        bearing(a).total_cmp(&bearing(b))
    });
    Some(AidArea {
        part: AidAreaPart::Quadrilateral,
        shape: AidShape::Ring { points },
    })
}

/// The corners of the polygon: closed only when corner 0 and every number up to it are held.
fn polygon(parts: &[&ExtentPart]) -> Option<AidArea> {
    let mut corners: Vec<(u16, Option<Position>)> = Vec::new();
    let mut lines = 0;
    for part in parts {
        if let Extent::PolygonCorner {
            number,
            lines: sent,
        } = part.extent
        {
            corners.retain(|(held, _)| *held != number);
            corners.push((number, part.position));
            lines = lines.max(sent);
        }
    }
    // Corner 0 is the last one.
    corners.sort_by_key(|(number, _)| if *number == 0 { u16::MAX } else { *number });
    let closing = corners.last().is_some_and(|(number, _)| *number == 0);
    let numbered = corners.len() - usize::from(closing);
    let in_order = (1..)
        .zip(corners.iter().take(numbered))
        .all(|(expected, (number, _))| *number == expected);
    // The count sent may be one short, but never more than one over the corners of a whole polygon.
    let enough = usize::from(lines) <= numbered + 1;
    let points: Vec<Position> = corners.iter().filter_map(|(_, at)| *at).collect();
    let all_placed = points.len() == corners.len();
    if points.len() < 2 {
        return None;
    }
    let shape = if closing && in_order && enough && all_placed && points.len() >= 3 {
        AidShape::Ring { points }
    } else {
        AidShape::Line {
            points,
            complete: false,
        }
    };
    Some(AidArea {
        part: AidAreaPart::Polygon,
        shape,
    })
}

/// The shapes of these parts.
pub(crate) fn areas(parts: &[&ExtentPart]) -> Vec<AidArea> {
    let mut areas = Vec::new();
    let mut from = Vec::new();
    let mut through = Vec::new();
    let mut sector_sides = Vec::new();
    let mut quadrilateral_sides = Vec::new();
    for part in parts {
        let Some(at) = part.position else {
            continue;
        };
        let circle = |part: AidAreaPart, radius: Option<f64>| {
            finite(radius).map(|radius| AidArea {
                part,
                shape: AidShape::Circle { centre: at, radius },
            })
        };
        match part.extent {
            Extent::Structure { radius, .. } => {
                areas.extend(circle(AidAreaPart::Structure, radius))
            }
            Extent::SwingCircle { radius } => {
                areas.extend(circle(AidAreaPart::SwingCircle, radius))
            }
            Extent::Circle { radius } => areas.extend(circle(AidAreaPart::Circle, radius)),
            Extent::Line {
                kind,
                bearing,
                length,
            } => {
                let Some(length) = finite(length).filter(|_| bearing.radians().is_finite()) else {
                    continue;
                };
                let edge = Edge {
                    at,
                    bearing,
                    length,
                };
                match kind {
                    AidLine::FromPosition => from.push(edge),
                    AidLine::ThroughPosition => through.push(edge),
                    AidLine::SectorSide => sector_sides.push(edge),
                    AidLine::QuadrilateralSide => quadrilateral_sides.push(edge),
                }
            }
            Extent::Movement { .. } | Extent::PolygonCorner { .. } => {}
        }
    }
    areas.extend(polygon(parts));
    for side in sector_sides {
        match from.iter().position(|line| line.at == side.at) {
            Some(index) => {
                let other = from.remove(index);
                areas.push(AidArea {
                    part: AidAreaPart::Sector,
                    shape: AidShape::Sector {
                        centre: side.at,
                        // The longer, so that nothing marked is left outside.
                        radius: side.length.max(other.length),
                        from: side.bearing,
                        to: other.bearing,
                    },
                });
            }
            None => areas.extend(line(AidAreaPart::Side, side, false)),
        }
    }
    let mut through = through.into_iter();
    for side in quadrilateral_sides {
        match through.next() {
            Some(other) => areas.extend(quadrilateral(other, side)),
            None => areas.extend(line(AidAreaPart::Side, side, true)),
        }
    }
    areas.extend(
        from.into_iter()
            .filter_map(|edge| line(AidAreaPart::LineFromPosition, edge, false)),
    );
    areas.extend(through.filter_map(|edge| line(AidAreaPart::LineThroughPosition, edge, true)));
    areas
}

#[cfg(test)]
mod tests;
