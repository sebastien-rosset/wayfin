//! The geometry of a dataset: its points, curves and surfaces as the model's nodes, edges, rings
//! and soundings.

use std::collections::HashMap;

use chart::model::{
    Edge, EdgeUse, Node, Quality, SetValue, Sounding, SoundingGroup, Typed, Value, Values,
};
use geodesy::Position;

use crate::s57::{Damage, Refusal, Warning};

use super::records::{COMPOSITE, CURVE, General, Name, Records, Use};
use super::{Bad, MAX_USES, refusal};

/// The information type that says how good a position is.
const SPATIAL_QUALITY: &str = "SpatialQuality";

/// A ring or line as its edges, with their direction.
pub(super) type Run = Vec<EdgeUse>;

pub(super) struct Surface {
    pub outer: Run,
    pub holes: Vec<Run>,
}

#[derive(Default)]
pub(super) struct Spatial {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub sounding_groups: Vec<SoundingGroup>,
    pub points: HashMap<u32, usize>,
    pub multi_points: HashMap<u32, usize>,
    /// Curves and composite curves as the edges they expand to.
    pub curves: HashMap<Name, Run>,
    pub surfaces: HashMap<u32, Surface>,
    /// The curve uses expanded so far.
    uses: usize,
}

fn put<K: std::hash::Hash + Eq, V>(map: &mut HashMap<K, V>, key: K, value: V) -> Result<(), Bad> {
    match map.insert(key, value) {
        None => Ok(()),
        Some(_) => Err(Damage::DuplicateName.into()),
    }
}

fn position(general: &General, latitude: i32, longitude: i32) -> Result<Position, Bad> {
    let latitude = general.origin[1] + f64::from(latitude) / general.factor[1];
    let longitude = general.origin[0] + f64::from(longitude) / general.factor[0];
    // `from_degrees` wraps a longitude, which here would hide a fault.
    if longitude.abs() > 180.0 {
        return Err(Damage::Coordinate.into());
    }
    Position::from_degrees(latitude, longitude).map_err(|_| Damage::Coordinate.into())
}

/// The quality of position that the information records about a spatial record state.
fn quality(
    records: &Records,
    record: (u32, usize),
    about: &[u32],
    warnings: &mut Vec<Warning>,
) -> Result<Quality, Bad> {
    let mut quality = Quality::default();
    let mut stated = false;
    for id in about {
        let information = records.informations.get(id).ok_or(Damage::Pointer)?;
        if information.class != SPATIAL_QUALITY {
            continue;
        }
        // Two statements about one position: neither can be trusted.
        if std::mem::replace(&mut stated, true) {
            return Err(Damage::Field.into());
        }
        // Read where they are: many records may share one information record.
        let simple = information
            .attributes
            .iter()
            .filter(|a| a.parts.is_empty())
            .map(|a| (a.name.as_str(), a));
        let parts = information
            .attributes
            .iter()
            .filter(|a| a.name == "horizontalPositionUncertainty")
            .flat_map(|a| &a.parts)
            .filter(|p| p.parts.is_empty() && p.name == "uncertaintyFixed")
            .map(|p| ("horizontalPositionUncertainty.uncertaintyFixed", p));
        for (name, attribute) in simple.chain(parts) {
            let readable = match name {
                "qualityOfHorizontalMeasurement" => {
                    quality.position = match attribute.text.parse() {
                        Ok(code @ 1..=11) => Value::Given(code),
                        _ => Value::Unknown,
                    };
                    attribute.text.is_empty() || quality.position != Value::Unknown
                }
                "horizontalPositionUncertainty.uncertaintyFixed" => {
                    let mut values = Values::default();
                    let read = values.set(Typed::PositionAccuracy, &attribute.text);
                    quality.accuracy = values.position_accuracy;
                    read.is_ok()
                }
                _ => true,
            };
            if !readable {
                warnings.push(Warning::Unreadable {
                    update: record.0,
                    record: record.1,
                    attribute: attribute.code,
                });
            }
        }
    }
    Ok(quality)
}

impl Spatial {
    pub fn new(
        records: &Records,
        general: &General,
        warnings: &mut Vec<Warning>,
    ) -> Result<Self, Refusal> {
        let mut spatial = Self::default();
        for point in &records.points {
            spatial
                .point(records, general, point, warnings)
                .map_err(|bad| refusal(Some(point.record), bad))?;
        }
        for multi in &records.multi_points {
            spatial
                .multi_point(records, general, multi, warnings)
                .map_err(|bad| refusal(Some(multi.record), bad))?;
        }
        // The position of each point as written, which a curve's ends must be at.
        let written: HashMap<u32, (i32, i32)> =
            records.points.iter().map(|p| (p.id, p.at)).collect();
        for curve in &records.curves {
            spatial
                .curve(records, general, curve, &written, warnings)
                .map_err(|bad| refusal(Some(curve.record), bad))?;
        }
        // In the order written: a composite refers only to what is before it.
        for composite in &records.composites {
            let at = |bad| refusal(Some(composite.record), bad);
            let run = spatial.expand(&composite.parts).map_err(at)?;
            put(&mut spatial.curves, (COMPOSITE, composite.id), run).map_err(at)?;
        }
        for surface in &records.surfaces {
            spatial
                .surface(surface)
                .map_err(|bad| refusal(Some(surface.record), bad))?;
        }
        Ok(spatial)
    }

    fn point(
        &mut self,
        records: &Records,
        general: &General,
        point: &super::records::Point,
        warnings: &mut Vec<Warning>,
    ) -> Result<(), Bad> {
        let quality = quality(
            records,
            (point.update, point.record),
            &point.about,
            warnings,
        )?;
        self.nodes.push(Node {
            position: position(general, point.at.0, point.at.1)?,
            quality,
        });
        put(&mut self.points, point.id, self.nodes.len() - 1)
    }

    fn multi_point(
        &mut self,
        records: &Records,
        general: &General,
        multi: &super::records::Multi,
        warnings: &mut Vec<Warning>,
    ) -> Result<(), Bad> {
        let quality = quality(
            records,
            (multi.update, multi.record),
            &multi.about,
            warnings,
        )?;
        let soundings = multi
            .at
            .iter()
            .map(|&(y, x, z)| {
                Ok(Sounding {
                    position: position(general, y, x)?,
                    depth: general.origin[2] + f64::from(z) / general.factor[2],
                })
            })
            .collect::<Result<Vec<_>, Bad>>()?;
        self.sounding_groups
            .push(SoundingGroup { soundings, quality });
        put(
            &mut self.multi_points,
            multi.id,
            self.sounding_groups.len() - 1,
        )
    }

    fn curve(
        &mut self,
        records: &Records,
        general: &General,
        curve: &super::records::Curve,
        written: &HashMap<u32, (i32, i32)>,
        warnings: &mut Vec<Warning>,
    ) -> Result<(), Bad> {
        let [start, end] = curve.ends;
        let node = |id| self.points.get(&id).copied().ok_or(Damage::Pointer);
        let (from, to) = (node(start)?, node(end)?);
        // A segment may repeat the position the one before ended at.
        let mut along: Vec<(i32, i32)> = Vec::new();
        for segment in &curve.segments {
            let repeated = usize::from(along.last().is_some_and(|l| segment.first() == Some(l)));
            along.extend(segment.iter().skip(repeated));
        }
        let [first, between @ .., last] = along.as_slice() else {
            return Err(Damage::Field.into());
        };
        if written.get(&start) != Some(first) || written.get(&end) != Some(last) {
            return Err(Damage::EndNode.into());
        }
        let between = between
            .iter()
            .map(|&(y, x)| position(general, y, x))
            .collect::<Result<Vec<_>, _>>()?;
        let quality = quality(
            records,
            (curve.update, curve.record),
            &curve.about,
            warnings,
        )?;
        self.edges.push(Edge {
            start: from,
            end: to,
            between,
            quality,
        });
        let used = EdgeUse {
            edge: self.edges.len() - 1,
            reversed: false,
            data_limit: false,
            masked: false,
        };
        put(&mut self.curves, (CURVE, curve.id), vec![used])
    }

    /// The edges of curves used one after another.
    pub fn expand(&mut self, parts: &[Use]) -> Result<Run, Bad> {
        let mut run = Vec::new();
        for part in parts {
            let edges = self.curves.get(&part.name).ok_or(Damage::Pointer)?;
            // Counted before it is copied, so that nesting cannot grow without bound.
            self.uses = self.uses.saturating_add(edges.len());
            if self.uses > MAX_USES {
                return Err(Bad::TooLarge);
            }
            if part.reversed {
                run.extend(edges.iter().rev().map(|&used| EdgeUse {
                    reversed: !used.reversed,
                    ..used
                }));
            } else {
                run.extend_from_slice(edges);
            }
        }
        Ok(run)
    }

    /// The nodes a use runs from and to. The edge is one of those held.
    pub fn ends_of(&self, used: EdgeUse) -> (usize, usize) {
        let edge = &self.edges[used.edge];
        if used.reversed {
            (edge.end, edge.start)
        } else {
            (edge.start, edge.end)
        }
    }

    fn surface(&mut self, surface: &super::records::Surface) -> Result<(), Bad> {
        let mut outer = None;
        let mut holes = Vec::new();
        for &(part, hole) in &surface.rings {
            let ring = self.expand(&[part])?;
            let mut at = None;
            for &used in &ring {
                let (from, to) = self.ends_of(used);
                if at.is_some_and(|at| at != from) {
                    return Err(Damage::Ring.into());
                }
                at = Some(to);
            }
            let start = ring.first().map(|&used| self.ends_of(used).0);
            if start.is_none() || start != at {
                return Err(Damage::Ring.into());
            }
            if hole {
                holes.push(ring);
            } else if outer.replace(ring).is_some() {
                return Err(Damage::Ring.into());
            }
        }
        let outer = outer.ok_or(Damage::Ring)?;
        put(&mut self.surfaces, surface.id, Surface { outer, holes })
    }
}
