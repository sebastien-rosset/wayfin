//! Depth figures that would lie on one another: the shallowest is drawn (SPEC-0278).

use std::collections::{BTreeMap, HashSet};

use engine_api::Position;

use super::instructions::Draw;
use super::picture::Frame;
use crate::pieces::{Point, Shape};
use crate::query::Stored;

/// The viewing group of depth figures.
const SOUNDINGS: i32 = 33010;

/// The room of one figure, in pixels: three digits and a subscript across, and one high.
const ROOM: (f64, f64) = (28.0, 16.0);

/// Where the depth figure of a drawing is; none when it is not one.
pub(super) fn figure(draw: &Draw) -> Option<Point> {
    let Draw::Symbol(place, symbol) = draw else {
        return None;
    };
    let (longitude, latitude) = symbol.at.filter(|_| place.viewing_group == SOUNDINGS)?;
    Position::from_degrees(latitude, longitude)
        .ok()
        .map(Point::new)
}

/// The places of the figures among the drawings that have no room: each lies on one that is no
/// deeper.
pub(super) fn crowded(
    frame: &Frame,
    features: &[Stored<'_>],
    draws: &[(usize, Draw)],
) -> HashSet<Point> {
    // A figure is drawn by several symbols at one place.
    let mut figures: BTreeMap<(i32, i32), Option<f64>> = BTreeMap::new();
    for (_, draw) in draws {
        if let Some(at) = figure(draw) {
            figures.insert((at.longitude, at.latitude), None);
        }
    }
    let soundings = features.iter().flat_map(|feature| feature.pieces);
    for piece in soundings {
        if let Shape::Soundings(all) = &piece.shape {
            for (at, depth) in all {
                if let Some(found) = figures.get_mut(&(at.longitude, at.latitude)) {
                    *found = Some(found.map_or(*depth, |other| other.min(*depth)));
                }
            }
        }
    }
    // The shallowest first; one of unknown depth before all, so that it is never left out for
    // another.
    let mut figures: Vec<_> = figures.into_iter().collect();
    figures.sort_by(|(at, depth), (other_at, other)| {
        let key = |depth: &Option<f64>| depth.unwrap_or(f64::NEG_INFINITY);
        key(depth)
            .total_cmp(&key(other))
            .then_with(|| at.cmp(other_at))
    });
    let mut taken: BTreeMap<(i64, i64), Vec<(f64, f64)>> = BTreeMap::new();
    let mut crowded = HashSet::new();
    for ((longitude, latitude), _) in figures {
        let at = Point {
            longitude,
            latitude,
        };
        let (x, y) = frame.pixel(at);
        // The squares of a grid of the room of a figure: only neighbours can be in the way.
        #[allow(clippy::cast_possible_truncation)]
        let square = ((x / ROOM.0).floor() as i64, (y / ROOM.1).floor() as i64);
        let on = (-1..=1).any(|across| {
            (-1..=1).any(|down| {
                let near = (
                    square.0.saturating_add(across),
                    square.1.saturating_add(down),
                );
                taken
                    .get(&near)
                    .is_some_and(|kept| kept.iter().any(|&kept| on_one_another(kept, (x, y))))
            })
        });
        if on {
            crowded.insert(at);
        } else {
            taken.entry(square).or_default().push((x, y));
        }
    }
    crowded
}

/// Whether two figures at these pixels would lie on one another.
fn on_one_another(one: (f64, f64), other: (f64, f64)) -> bool {
    (one.0 - other.0).abs() < ROOM.0 && (one.1 - other.1).abs() < ROOM.1
}

#[cfg(test)]
mod tests;
