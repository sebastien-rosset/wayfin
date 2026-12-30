//! The side of each lateral mark that is outside its buoyed channel (SPEC-0205). A pair of marks
//! says where the channel is; a single mark needs the direction of buoyage, and without it has no
//! side. A junction mark has a channel on each side, so it has none either; it still tells the side
//! of the mark it pairs with.

use chart::buoyage::{GATE, junction, pairs, port_hand};
use chart::model::{Class, Value};
use chart::pieces::{Point, Shape};
use chart::plane::{Plane, Xy, crossing};
use chart::query::{Stored, marks};
use geodesy::Position;

/// The line from a lateral mark away from its channel: a leg over it passes outside.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Side {
    pub(crate) mark: Point,
    pub(crate) end: Point,
    /// The number of the mark among the features.
    pub(crate) feature: usize,
}

impl Side {
    /// Where the leg from `a` to `b` on the plane passes outside the mark, as a part of the leg.
    pub(crate) fn crossed(&self, plane: &Plane, a: Xy, b: Xy) -> Option<f64> {
        crossing(a, b, plane.xy(self.mark), plane.xy(self.end))
    }
}

/// The sides of the lateral marks among the features that `keep` takes.
pub(crate) fn sides(features: &[Stored<'_>], keep: &dyn Fn(&Stored<'_>) -> bool) -> Vec<Side> {
    let lateral: Vec<(bool, Point, usize)> = features
        .iter()
        .enumerate()
        .filter(|(_, f)| matches!(f.class, Class::LateralBuoy | Class::LateralBeacon) && keep(f))
        .filter_map(|(number, f)| {
            let port = port_hand(f.record.told())?;
            let at = f.pieces.iter().find_map(|piece| match piece.shape {
                Shape::Point(at) => Some(at),
                _ => None,
            })?;
            Some((port, at, number))
        })
        .collect();
    let Some(plane) = lateral.first().and_then(|&(_, at, _)| plane_at(at)) else {
        return Vec::new();
    };
    let on_plane: Vec<(bool, Xy)> = lateral
        .iter()
        .map(|&(port, at, _)| (port, plane.xy(at)))
        .collect();
    // The way from each mark out of its channel, as a unit of the plane.
    let mut outward: Vec<Option<Xy>> = vec![None; lateral.len()];
    for (port, starboard) in pairs(&on_plane) {
        let (Some(&(_, p)), Some(&(_, s))) = (on_plane.get(port), on_plane.get(starboard)) else {
            continue;
        };
        let apart = (p.x - s.x).hypot(p.y - s.y);
        if apart <= 0.0 {
            continue;
        }
        let away = Xy {
            x: (p.x - s.x) / apart,
            y: (p.y - s.y) / apart,
        };
        if let Some(out) = outward.get_mut(port) {
            *out = Some(away);
        }
        if let Some(out) = outward.get_mut(starboard) {
            *out = Some(Xy {
                x: -away.x,
                y: -away.y,
            });
        }
    }
    let stated: Vec<(&Shape, f64)> = features
        .iter()
        .filter(|f| f.class == Class::LocalDirectionOfBuoyage && keep(f))
        .filter_map(|f| match marks(f.record.told()).orientation {
            Value::Given(direction) => Some((f, direction.radians())),
            Value::Absent | Value::Unknown => None,
        })
        .flat_map(|(f, direction)| f.pieces.iter().map(move |p| (&p.shape, direction)))
        .collect();
    lateral
        .iter()
        .zip(outward)
        .filter_map(|(&(port, mark, feature), out)| {
            if features
                .get(feature)
                .is_some_and(|f| junction(f.record.told()))
            {
                return None;
            }
            let out = out.or_else(|| {
                let at = plane.xy(mark);
                let &(_, direction) = stated.iter().find(
                    |(shape, _)| matches!(shape, Shape::Area(rings) if plane.holds(rings, at)),
                )?;
                // The channel is to starboard of a port-hand mark, going the way of buoyage.
                let quarter = std::f64::consts::FRAC_PI_2;
                let bearing = direction + if port { -quarter } else { quarter };
                Some(Xy {
                    x: bearing.sin(),
                    y: bearing.cos(),
                })
            })?;
            let at = plane.xy(mark);
            let end = plane.point(Xy {
                x: at.x + out.x * GATE,
                y: at.y + out.y * GATE,
            });
            Some(Side { mark, end, feature })
        })
        .collect()
}

fn plane_at(at: Point) -> Option<Plane> {
    let (longitude, latitude) = at.degrees();
    Position::from_degrees(latitude, longitude)
        .ok()
        .map(Plane::at)
}
