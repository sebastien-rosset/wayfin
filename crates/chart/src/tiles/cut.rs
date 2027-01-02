//! Cutting a cell into tiles.
//!
//! Positions are projected once onto a world one unit wide, then scaled for each level.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::PI;

use geodesy::Position;

use super::{Address, Area, EXTENT, Line, MARGIN, Mark, Place, Tile};
use crate::model::{Cell, EdgeUse, Geometry, Value};

/// The deepest level.
const DEEPEST: u8 = 20;
/// The most tiles of the finest level of a cell.
const MOST_TILES: f64 = 4096.0;
/// A 256th of a tile side at the finest level, in metres on the chart at its scale.
const PIXEL: f64 = 0.0003;
/// The metres round the equator of Web Mercator.
const ROUND: f64 = 40_075_016.686;
/// The scale taken for a cell that names none.
const NO_SCALE: u32 = 50_000;
/// The latitude at which Web Mercator ends.
const EDGE: f64 = 85.05;
/// How far a simplified line may be from the whole one, in units; rounding adds under one more.
const TOLERANCE: f64 = 0.25;

/// A place on the world or on a level: east, then south.
type At = [f64; 2];

/// Projects positions with no break at 180°: longitudes are taken within half a turn of one.
struct World {
    about: f64,
}

impl World {
    fn place(&self, position: Position) -> At {
        let turns = (position.longitude_degrees() - self.about + 180.0).rem_euclid(360.0) - 180.0;
        let longitude = self.about + turns;
        let latitude = position.latitude_degrees().clamp(-EDGE, EDGE).to_radians();
        [
            (longitude + 180.0) / 360.0,
            (1.0 - latitude.tan().asinh() / PI) / 2.0,
        ]
    }
}

/// The west, north, east and south of places.
fn bounds(places: impl Iterator<Item = At>) -> Option<[f64; 4]> {
    places.fold(None, |all, [x, y]| {
        let [west, north, east, south] = all.unwrap_or([x, y, x, y]);
        Some([west.min(x), north.min(y), east.max(x), south.max(y)])
    })
}

/// The levels of a cell of a compilation scale whose places are within `bounds` on a world one
/// unit wide, whose middle is at `latitude`: the finest first.
#[must_use]
pub fn levels(scale: u32, latitude: f64, [across, down]: [f64; 2]) -> Vec<u8> {
    let tile = ROUND * latitude.clamp(-EDGE, EDGE).to_radians().cos();
    let wanted = (tile / (256.0 * PIXEL * f64::from(scale.max(1))))
        .log2()
        .ceil();
    let mut zoom = wanted.clamp(0.0, f64::from(DEEPEST)) as u8;
    let tiles = |zoom: u8| {
        let side = f64::from(1_u32 << zoom);
        (across * side + 1.0) * (down * side + 1.0)
    };
    while zoom > 0 && tiles(zoom) > MOST_TILES {
        zoom -= 1;
    }
    let mut found = vec![zoom];
    while zoom > 0 && across.max(down) * f64::from(1_u32 << zoom) > 1.0 {
        zoom = zoom.saturating_sub(2);
        found.push(zoom);
    }
    found
}

/// The line with the places that are within [`TOLERANCE`] of what is kept left out.
fn simplified(line: &[At]) -> Vec<At> {
    if line.len() <= 2 {
        return line.to_vec();
    }
    let mut kept = vec![false; line.len()];
    let mut spans = vec![(0, line.len() - 1)];
    while let Some((first, last)) = spans.pop() {
        kept[first] = true;
        kept[last] = true;
        let farthest = (first + 1..last)
            .map(|at| (at, away(line[at], line[first], line[last])))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((at, far)) = farthest
            && far > TOLERANCE
        {
            spans.push((first, at));
            spans.push((at, last));
        }
    }
    let pairs = line.iter().zip(kept);
    pairs.filter_map(|(&at, kept)| kept.then_some(at)).collect()
}

/// How far a place is from the segment.
fn away([x, y]: At, [ax, ay]: At, [bx, by]: At) -> f64 {
    let (dx, dy) = (bx - ax, by - ay);
    let length = dx * dx + dy * dy;
    let part = if length > 0.0 {
        (((x - ax) * dx + (y - ay) * dy) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (x - ax - part * dx).hypot(y - ay - part * dy)
}

/// The part of a ring on one side of a column or row line.
fn half(ring: &[At], axis: usize, limit: f64, keep_above: bool) -> Vec<At> {
    let inside = |at: At| (at[axis] >= limit) == keep_above || at[axis] == limit;
    let mut out = Vec::with_capacity(ring.len() + 4);
    for (i, &b) in ring.iter().enumerate() {
        let a = ring[(i + ring.len() - 1) % ring.len()];
        if inside(a) != inside(b) {
            let part = (limit - a[axis]) / (b[axis] - a[axis]);
            let mut at = [a[0] + part * (b[0] - a[0]), a[1] + part * (b[1] - a[1])];
            at[axis] = limit;
            out.push(at);
        }
        if inside(b) {
            out.push(b);
        }
    }
    out
}

fn band(ring: &[At], axis: usize, [low, high]: [f64; 2]) -> Vec<At> {
    half(&half(ring, axis, low, true), axis, high, false)
}

/// The part of the segment within the box, as shares of its length.
fn within(a: At, b: At, low: At, high: At) -> Option<(f64, f64)> {
    let (mut from, mut to) = (0.0_f64, 1.0_f64);
    for axis in 0..2 {
        let step = b[axis] - a[axis];
        if step == 0.0 {
            if a[axis] < low[axis] || a[axis] > high[axis] {
                return None;
            }
            continue;
        }
        let (one, other) = ((low[axis] - a[axis]) / step, (high[axis] - a[axis]) / step);
        from = from.max(one.min(other));
        to = to.min(one.max(other));
    }
    (from < to).then_some((from, to))
}

/// The numbers of the tiles whose margin reaches from `low` to `high`, in units of a level.
fn reached(low: f64, high: f64) -> std::ops::RangeInclusive<i64> {
    let (extent, margin) = (f64::from(EXTENT), f64::from(MARGIN));
    let number = |at: f64| (at / extent).floor() as i64;
    number(low - margin)..=number(high + margin)
}

/// The sides of a tile with its margin.
fn sides(number: i64) -> [f64; 2] {
    let first = number as f64 * f64::from(EXTENT);
    [
        first - f64::from(MARGIN),
        first + f64::from(EXTENT + MARGIN),
    ]
}

/// The place in the tile of that column and row.
fn local([x, y]: At, column: i64, row: i64) -> Place {
    let part = |at: f64, number: i64| {
        (at - number as f64 * f64::from(EXTENT))
            .round()
            .clamp(f64::from(i16::MIN), f64::from(i16::MAX)) as i16
    };
    [part(x, column), part(y, row)]
}

struct Level<'a> {
    zoom: u8,
    tiles: &'a mut BTreeMap<Address, Tile>,
}

impl Level<'_> {
    /// The tile of that column and row; none for a row off the world.
    fn tile(&mut self, column: i64, row: i64) -> Option<&mut Tile> {
        let side = 1_i64 << self.zoom;
        if !(0..side).contains(&row) {
            return None;
        }
        let address = Address {
            zoom: self.zoom,
            x: u32::try_from(column.rem_euclid(side)).ok()?,
            y: u32::try_from(row).ok()?,
        };
        Some(self.tiles.entry(address).or_default())
    }

    fn line(&mut self, edge: u32, places: &[At]) {
        let Some([west, north, east, south]) = bounds(places.iter().copied()) else {
            return;
        };
        for column in reached(west, east) {
            for row in reached(north, south) {
                let [left, right] = sides(column);
                let [top, bottom] = sides(row);
                let (low, high) = ([left, top], [right, bottom]);
                let mut runs: Vec<(f64, Vec<At>)> = Vec::new();
                let (mut along, mut open) = (0.0, false);
                for pair in places.windows(2) {
                    let (a, b) = (pair[0], pair[1]);
                    let length = (b[0] - a[0]).hypot(b[1] - a[1]);
                    match within(a, b, low, high) {
                        Some((from, to)) => {
                            let on = |part: f64| {
                                [a[0] + part * (b[0] - a[0]), a[1] + part * (b[1] - a[1])]
                            };
                            match runs.last_mut() {
                                Some((_, run)) if open && from == 0.0 => run.push(on(to)),
                                _ => runs.push((along + from * length, vec![on(from), on(to)])),
                            }
                            open = to == 1.0;
                        }
                        None => open = false,
                    }
                    along += length;
                }
                for (along, run) in runs {
                    let mut places: Vec<Place> =
                        run.into_iter().map(|at| local(at, column, row)).collect();
                    places.dedup();
                    if places.len() < 2 {
                        continue;
                    }
                    if let Some(tile) = self.tile(column, row) {
                        tile.lines.push(Line {
                            edge,
                            along: along as f32,
                            places,
                        });
                    }
                }
            }
        }
    }

    fn area(
        &mut self,
        feature: u32,
        rings: &[Vec<At>],
        triangulate: &impl Fn(&[Place], &[usize]) -> Vec<u32>,
    ) {
        let Some((outer, holes)) = rings.split_first() else {
            return;
        };
        let Some([west, north, east, south]) = bounds(outer.iter().copied()) else {
            return;
        };
        for column in reached(west, east) {
            // Cut to the column once, and then to each row of it.
            let strips: Vec<Vec<At>> = std::iter::once(outer)
                .chain(holes)
                .map(|ring| band(ring, 0, sides(column)))
                .collect();
            for row in reached(north, south) {
                let mut corners: Vec<Place> = Vec::new();
                let mut starts = Vec::new();
                for (number, strip) in strips.iter().enumerate() {
                    let ring = band(strip, 1, sides(row));
                    let mut ring: Vec<Place> =
                        ring.into_iter().map(|at| local(at, column, row)).collect();
                    ring.dedup();
                    if ring.len() > 1 && ring.first() == ring.last() {
                        ring.pop();
                    }
                    if ring.len() < 3 {
                        if number == 0 {
                            break;
                        }
                        continue;
                    }
                    if number > 0 {
                        starts.push(corners.len());
                    }
                    corners.extend(ring);
                }
                if corners.is_empty() {
                    continue;
                }
                let triangles = triangulate(&corners, &starts);
                if triangles.is_empty() {
                    continue;
                }
                if let Some(tile) = self.tile(column, row) {
                    tile.areas.push(Area {
                        feature,
                        corners,
                        triangles,
                    });
                }
            }
        }
    }

    fn mark(&mut self, feature: u32, [x, y]: At, depth: Option<f32>) {
        let number = |at: f64| (at / f64::from(EXTENT)).floor() as i64;
        let (column, row) = (number(x), number(y));
        let at = local([x, y], column, row);
        if let Some(tile) = self.tile(column, row) {
            tile.marks.push(Mark { feature, at, depth });
        }
    }
}

/// The ring of the edges that a run names, each as it was simplified.
fn ring(run: &[EdgeUse], edges: &BTreeMap<usize, Vec<At>>) -> Vec<At> {
    let mut places: Vec<At> = Vec::new();
    for used in run {
        let Some(edge) = edges.get(&used.edge) else {
            continue;
        };
        let mut next = edge.clone();
        if used.reversed {
            next.reverse();
        }
        let joined = places.last() == next.first();
        places.extend(next.into_iter().skip(usize::from(joined)));
    }
    // A ring ends where it starts.
    if places.len() > 1 && places.first() == places.last() {
        places.pop();
    }
    places
}

/// The tiles of a cell. `triangulate` takes the corners of an area's rings, the outer first, and
/// where each hole starts, and gives three corners for each triangle.
#[must_use]
pub fn cut(
    cell: &Cell,
    triangulate: impl Fn(&[Place], &[usize]) -> Vec<u32>,
) -> BTreeMap<Address, Tile> {
    let mut used = BTreeSet::new();
    for feature in cell.features() {
        match &feature.geometry {
            Geometry::Lines(lines) => used.extend(lines.iter().flatten().map(|one| one.edge)),
            Geometry::Area { outer, holes } => {
                used.extend(
                    outer
                        .iter()
                        .chain(holes.iter().flatten())
                        .map(|one| one.edge),
                );
            }
            Geometry::None | Geometry::Point(_) | Geometry::Soundings(_) => {}
        }
    }
    let edge = |number: usize| {
        cell.positions(&[EdgeUse {
            edge: number,
            reversed: false,
            data_limit: false,
            masked: false,
        }])
    };
    let first = cell
        .nodes()
        .iter()
        .map(|node| node.position)
        .chain(
            cell.sounding_groups()
                .iter()
                .flat_map(|group| group.soundings.iter().map(|sounding| sounding.position)),
        )
        .next();
    let world = World {
        about: first.map_or(0.0, |at| at.longitude_degrees()),
    };
    let projected: BTreeMap<usize, Vec<At>> = used
        .iter()
        .map(|&number| {
            let places = edge(number).into_iter().map(|at| world.place(at));
            (number, places.collect())
        })
        .collect();
    let all = projected
        .values()
        .flatten()
        .copied()
        .chain(cell.nodes().iter().map(|node| world.place(node.position)))
        .chain(
            cell.sounding_groups()
                .iter()
                .flat_map(|group| group.soundings.iter().map(|one| world.place(one.position))),
        );
    let Some([west, north, east, south]) = bounds(all) else {
        return BTreeMap::new();
    };
    let scale = match cell.header().scale {
        Value::Given(scale) => scale,
        Value::Absent | Value::Unknown => NO_SCALE,
    };
    // The latitude of the middle, back from the projection.
    let latitude = (PI * (1.0 - (north + south))).sinh().atan().to_degrees();

    let mut tiles = BTreeMap::new();
    for zoom in levels(scale, latitude, [east - west, south - north]) {
        let side = f64::from(1_u32 << zoom) * f64::from(EXTENT);
        let on = |at: At| [at[0] * side, at[1] * side];
        let edges: BTreeMap<usize, Vec<At>> = projected
            .iter()
            .map(|(&number, places)| {
                let places: Vec<At> = places.iter().map(|&at| on(at)).collect();
                (number, simplified(&places))
            })
            .collect();
        let mut level = Level {
            zoom,
            tiles: &mut tiles,
        };
        for (&number, places) in &edges {
            if let Ok(number) = u32::try_from(number) {
                level.line(number, places);
            }
        }
        for (place, feature) in cell.features().iter().enumerate() {
            let Ok(place) = u32::try_from(place) else {
                continue;
            };
            match &feature.geometry {
                Geometry::Area { outer, holes } => {
                    let rings: Vec<Vec<At>> = std::iter::once(outer)
                        .chain(holes)
                        .map(|run| ring(run, &edges))
                        .collect();
                    level.area(place, &rings, &triangulate);
                }
                Geometry::Point(node) => {
                    if let Some(node) = cell.nodes().get(*node) {
                        level.mark(place, on(world.place(node.position)), None);
                    }
                }
                Geometry::Soundings(groups) => {
                    let groups = groups
                        .iter()
                        .filter_map(|&at| cell.sounding_groups().get(at));
                    for sounding in groups.flat_map(|group| &group.soundings) {
                        let depth = Some(sounding.depth as f32);
                        level.mark(place, on(world.place(sounding.position)), depth);
                    }
                }
                Geometry::None | Geometry::Lines(_) => {}
            }
        }
    }
    tiles.retain(|_, tile| *tile != Tile::default());
    tiles
}

#[cfg(test)]
mod tests;
