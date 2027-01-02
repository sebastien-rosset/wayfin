//! The zones as a map, and their changes along a route (SPEC-0317).

use std::collections::HashMap;
use std::fmt;

use geodesy::rhumb_line;
use geodesy::{Distance, Position};

use crate::{SCALE, ZoneFile};

/// The parts of the larger side of an area below which its outlines are not told apart: about a
/// pixel of a screen that wide.
const DETAIL: f64 = 1_000.0;
/// How far to each side of an outline the zones are compared, in degrees: about a kilometre.
const BESIDE: f64 = 0.01;
/// The longest piece of an outline that is judged as one, in parts of the larger side of the area.
const PIECES: f64 = 100.0;
/// The places across and down an area that are looked at for labels.
const COLUMNS: usize = 24;
const ROWS: usize = 16;
/// The fewest places of a part that has a label, where there is more than one part.
const LABELLED: usize = 3;
/// How far apart a route is looked at, in metres.
const STRIDE: f64 = 2_000.0;
/// How many times the stride with a change in it is halved: to within 70 metres.
const HALVINGS: u32 = 5;
/// The longest route, in metres: one and a quarter times round the world.
const LONGEST: f64 = 50_000_000.0;

/// A part of the world, in degrees; `west` is above `east` across the 180° meridian.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    /// Its southern edge.
    pub south: f64,
    /// Its northern edge.
    pub north: f64,
    /// Its western edge.
    pub west: f64,
    /// Its eastern edge.
    pub east: f64,
}

/// The label of one part of a map with one offset.
#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    /// A place inside the part.
    pub at: Position,
    /// The zone at that place.
    pub zone: String,
    /// Seconds ahead of UTC.
    pub offset: i32,
    /// Whether it is a nautical zone of the open sea.
    pub sea: bool,
}

/// The zones of an area at an instant.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Map {
    /// Lines across which the offset differs. None crosses the 180° meridian.
    pub lines: Vec<Vec<Position>>,
    /// The nautical zones: the rings of each polygon.
    pub sea: Vec<Vec<Vec<Position>>>,
    /// One label for each part with one offset that is large enough.
    pub labels: Vec<Label>,
}

/// Where a route enters a country's waters with another offset.
#[derive(Debug, Clone, PartialEq)]
pub struct Crossing {
    /// Where.
    pub at: Position,
    /// When the boat is there, ms since 1970 UTC.
    pub time: i64,
    /// The zone entered.
    pub zone: String,
    /// The offset of the last country's zone, or of the departure, in seconds.
    pub before: i32,
    /// The offset of the zone entered, in seconds.
    pub after: i32,
}

/// Why there is no map or no crossings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapError {
    /// The bounds are no part of the world.
    Bounds,
    /// A speed is a number above zero.
    Speed,
    /// A route has two positions at least.
    ShortRoute,
    /// The route is longer than one and a quarter times round the world.
    LongRoute,
    /// The route ends at a time that no calendar has.
    Calendar,
}

impl fmt::Display for MapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Bounds => "that is no area",
            Self::Speed => "a speed is above zero",
            Self::ShortRoute => "a route has two positions at least",
            Self::LongRoute => "the route is too long",
            Self::Calendar => "the route ends beyond the calendar",
        })
    }
}

impl std::error::Error for MapError {}

/// Whether a zone is one of the open sea.
fn at_sea(zone: &str) -> bool {
    zone.starts_with("Etc/")
}

fn wrapped(longitude: f64) -> f64 {
    (longitude + 180.0).rem_euclid(360.0) - 180.0
}

/// A position; -180 reads back as 180, so the western side of the meridian is kept just east.
fn place(longitude: f64, latitude: f64) -> Option<Position> {
    let longitude = longitude.clamp(-179.999_999_9, 180.0);
    Position::from_degrees(latitude.clamp(-90.0, 90.0), longitude).ok()
}

impl Bounds {
    fn valid(&self) -> bool {
        let latitudes = -90.0 <= self.south && self.south <= self.north && self.north <= 90.0;
        latitudes && self.west.abs() <= 180.0 && self.east.abs() <= 180.0
    }

    /// The degrees of longitude from its western edge to its eastern.
    fn across(&self) -> f64 {
        if self.west <= self.east {
            self.east - self.west
        } else {
            self.east - self.west + 360.0
        }
    }

    /// Its parts on each side of the meridian, as western and eastern edges.
    fn sides(&self) -> Vec<(f64, f64)> {
        if self.west <= self.east {
            vec![(self.west, self.east)]
        } else {
            vec![(self.west, 180.0), (-180.0, self.east)]
        }
    }
}

/// The offsets of one instant, each zone worked out once.
struct Offsets<'a> {
    file: &'a ZoneFile,
    seconds: i64,
    held: HashMap<String, i32>,
}

impl Offsets<'_> {
    fn of(&mut self, zone: &str) -> i32 {
        if let Some(&offset) = self.held.get(zone) {
            return offset;
        }
        let offset = self.file.offset(zone, self.seconds).unwrap_or(0);
        self.held.insert(zone.to_owned(), offset);
        offset
    }

    fn at(&mut self, longitude: f64, latitude: f64) -> i32 {
        let file = self.file;
        match place(wrapped(longitude), latitude) {
            Some(position) => self.of(file.zone_at(position)),
            None => 0,
        }
    }

    /// Whether the offset differs beside a segment, at a share of the way along it.
    fn differ(&mut self, a: (f64, f64), b: (f64, f64), share: f64) -> bool {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let length = dx.hypot(dy);
        if length == 0.0 {
            return false;
        }
        let middle = (a.0 + dx * share, a.1 + dy * share);
        let (nx, ny) = (-dy / length * BESIDE, dx / length * BESIDE);
        self.at(middle.0 + nx, middle.1 + ny) != self.at(middle.0 - nx, middle.1 - ny)
    }
}

/// The places in a ring of its outline: one point for each cell of a grid that it passes through,
/// and the last, which closes it.
fn thinned(ring: &[(f64, f64)], cell: f64) -> Vec<usize> {
    let key = |(x, y): (f64, f64)| ((x / cell).floor(), (y / cell).floor());
    let mut out: Vec<usize> = Vec::new();
    let mut held = None;
    for (index, &point) in ring.iter().enumerate() {
        if held != Some(key(point)) {
            held = Some(key(point));
            out.push(index);
        }
    }
    if let Some(last) = ring.len().checked_sub(1)
        && out.last() != Some(&last)
    {
        out.push(last);
    }
    out
}

/// Adds the stretches of the outline of a ring across which the offset differs, of those that
/// meet a box (west, south, east, north). What is drawn is the outline; where the sides are
/// compared is on the ring itself, since an outline strays from it by more than the distance to a
/// side.
fn lines(
    offsets: &mut Offsets<'_>,
    ring: &[(f64, f64)],
    kept: &[usize],
    longest: f64,
    shown: [f64; 4],
    out: &mut Vec<Vec<Position>>,
) {
    let [west, south, east, north] = shown;
    let seen = |a: (f64, f64), b: (f64, f64)| {
        a.0.max(b.0) >= west
            && a.0.min(b.0) <= east
            && a.1.max(b.1) >= south
            && a.1.min(b.1) <= north
    };
    let mut run: Vec<Position> = Vec::new();
    let mut end = |run: &mut Vec<Position>| {
        if run.len() > 1 {
            out.push(std::mem::take(run));
        }
        run.clear();
    };
    for pair in kept.windows(2) {
        let (first, last) = (pair[0], pair[1]);
        let (Some(&a), Some(&b)) = (ring.get(first), ring.get(last)) else {
            continue;
        };
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let pieces = (dx.hypot(dy) / longest).ceil().clamp(1.0, 4_000.0) as u32;
        let along = |piece: u32| {
            let share = f64::from(piece) / f64::from(pieces);
            (a.0 + dx * share, a.1 + dy * share)
        };
        #[allow(clippy::cast_precision_loss)]
        let segments = (last - first) as f64;
        for piece in 0..pieces {
            let (from, to) = (along(piece), along(piece + 1));
            // The point of the ring that stands for the middle of the piece.
            let within = (f64::from(piece) + 0.5) / f64::from(pieces) * segments;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let segment = first + within.floor() as usize;
            let (Some(&c), Some(&d)) = (ring.get(segment), ring.get(segment + 1)) else {
                continue;
            };
            if !(seen(from, to) && offsets.differ(c, d, within.fract())) {
                end(&mut run);
                continue;
            }
            if run.is_empty() {
                run.extend(place(from.0, from.1));
            }
            run.extend(place(to.0, to.1));
        }
    }
    end(&mut run);
}

/// The connected parts of a grid, row by row, whose places are alike.
fn parts<T: PartialEq>(places: &[T], columns: usize) -> Vec<Vec<usize>> {
    let mut taken = vec![false; places.len()];
    let mut parts = Vec::new();
    for start in 0..places.len() {
        if taken[start] {
            continue;
        }
        taken[start] = true;
        // The part is its own queue, looked at no further than there are places: whatever is
        // wrong below, this ends.
        let mut part = vec![start];
        for next in 0..places.len() {
            let Some(&index) = part.get(next) else {
                break;
            };
            let column = index % columns;
            let beside = [
                (column > 0).then(|| index - 1),
                (column + 1 < columns).then(|| index + 1),
                index.checked_sub(columns),
                Some(index + columns),
            ];
            for other in beside.into_iter().flatten() {
                if places.get(other) == places.get(start) && !taken[other] {
                    taken[other] = true;
                    part.push(other);
                }
            }
        }
        part.sort_unstable();
        parts.push(part);
    }
    parts
}

/// The place of a part that is nearest to its middle.
fn middle(part: &[usize], columns: usize) -> Option<usize> {
    #[allow(clippy::cast_precision_loss)]
    let grid = |index: usize| ((index % columns) as f64, (index / columns) as f64);
    #[allow(clippy::cast_precision_loss)]
    let count = part.len() as f64;
    let sum = part
        .iter()
        .map(|&index| grid(index))
        .fold((0.0, 0.0), |sum: (f64, f64), at| {
            (sum.0 + at.0, sum.1 + at.1)
        });
    let (x, y) = (sum.0 / count, sum.1 / count);
    let away = |index: usize| (grid(index).0 - x).hypot(grid(index).1 - y);
    part.iter()
        .copied()
        .min_by(|&a, &b| away(a).total_cmp(&away(b)))
}

/// A latitude as its northing on a Mercator map, in the degrees of the equator.
fn northing(latitude: f64) -> f64 {
    let latitude = latitude.clamp(-89.9, 89.9).to_radians();
    latitude.tan().asinh().to_degrees()
}

/// A convex four-sided shape as a Mercator map has it, its longitudes following on from the first
/// corner's, which may take them past 180.
struct Quad {
    corners: [(f64, f64); 4],
    latitudes: (f64, f64),
}

impl Quad {
    fn new(corners: &[Position; 4]) -> Option<Self> {
        let mut longitude = corners[0].longitude_degrees();
        let points = corners.map(|corner| {
            longitude += wrapped(corner.longitude_degrees() - longitude);
            (longitude, northing(corner.latitude_degrees()))
        });
        let latitudes = corners.map(|corner| corner.latitude_degrees());
        let latitudes = latitudes.iter().fold((90.0_f64, -90.0_f64), |held, &at| {
            (held.0.min(at), held.1.max(at))
        });
        let quad = Self {
            corners: points,
            latitudes,
        };
        // Convex when it turns the same way at every corner.
        let turns: Vec<f64> = (0..4)
            .map(|i| turn(points[i], points[(i + 1) % 4], points[(i + 2) % 4]))
            .collect();
        (turns.iter().all(|&t| t > 0.0) || turns.iter().all(|&t| t < 0.0)).then_some(quad)
    }

    /// The box around it.
    fn bounds(&self) -> Bounds {
        let longitudes = self.corners.map(|corner| corner.0);
        let west = longitudes.iter().copied().fold(f64::INFINITY, f64::min);
        let east = longitudes.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let (west, east) = if east - west >= 360.0 {
            (-180.0, 180.0)
        } else {
            let from = if west < -180.0 { west + 360.0 } else { west };
            let to = if east > 180.0 { east - 360.0 } else { east };
            (from, to)
        };
        Bounds {
            south: self.latitudes.0,
            north: self.latitudes.1,
            west,
            east,
        }
    }

    fn holds(&self, position: Position) -> bool {
        let middle = self.corners.iter().map(|c| c.0).sum::<f64>() / 4.0;
        let at = (
            middle + wrapped(position.longitude_degrees() - middle),
            northing(position.latitude_degrees()),
        );
        let turns: Vec<f64> = (0..4)
            .map(|i| turn(self.corners[i], self.corners[(i + 1) % 4], at))
            .collect();
        turns.iter().all(|&t| t >= 0.0) || turns.iter().all(|&t| t <= 0.0)
    }
}

/// Which way, and how sharply, the way from `a` by `b` to `c` turns.
fn turn(a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> f64 {
    (b.0 - a.0) * (c.1 - b.1) - (b.1 - a.1) * (c.0 - b.0)
}

/// One label for each connected part of the places with one offset, on land or at sea.
fn labels(offsets: &mut Offsets<'_>, bounds: &Bounds, seen: Option<&Quad>) -> Vec<Label> {
    let (width, height) = (bounds.across(), bounds.north - bounds.south);
    let mut places = Vec::new();
    for row in 0..ROWS {
        for column in 0..COLUMNS {
            #[allow(clippy::cast_precision_loss)]
            let (x, y) = (
                (column as f64 + 0.5) / COLUMNS as f64,
                (row as f64 + 0.5) / ROWS as f64,
            );
            let longitude = wrapped(bounds.west + width * x);
            let Some(position) = place(longitude, bounds.south + height * y) else {
                continue;
            };
            let zone = offsets.file.zone_at(position).to_owned();
            let offset = offsets.of(&zone);
            // A place out of sight keeps its square of the grid and is no part of anything.
            places.push(seen.is_none_or(|seen| seen.holds(position)).then(|| Label {
                at: position,
                sea: at_sea(&zone),
                zone,
                offset,
            }));
        }
    }
    let alike: Vec<Option<(i32, bool)>> = places
        .iter()
        .map(|p| p.as_ref().map(|p| (p.offset, p.sea)))
        .collect();
    let mut parts = parts(&alike, COLUMNS);
    parts.retain(|part| {
        part.first()
            .is_some_and(|&i| alike.get(i).is_some_and(Option::is_some))
    });
    let alone = parts.len() == 1;
    let kind = |part: &Vec<usize>| part.first().and_then(|&i| alike.get(i).copied().flatten());
    let mut chosen: Vec<&Vec<usize>> = parts
        .iter()
        .filter(|part| alone || part.len() >= LABELLED)
        .collect();
    // In a turned view, every offset seen is named, though its parts are all small.
    if seen.is_some() {
        let mut small: Vec<&Vec<usize>> = parts.iter().collect();
        small.sort_by_key(|part| std::cmp::Reverse(part.len()));
        for part in small {
            if !chosen.iter().any(|held| kind(held) == kind(part)) {
                chosen.push(part);
            }
        }
    }
    chosen
        .into_iter()
        .filter_map(|part| places.get(middle(part, COLUMNS)?).cloned().flatten())
        .collect()
}

impl ZoneFile {
    /// The zones of an area at an instant, in seconds since 1970 UTC.
    ///
    /// # Errors
    ///
    /// [`MapError::Bounds`] for bounds that are no part of the world.
    pub fn map(&self, bounds: &Bounds, unix_seconds: i64) -> Result<Map, MapError> {
        self.mapped(bounds, unix_seconds, None)
    }

    /// The map of `bounds`, labelled within `seen` when only that much of it is looked at.
    fn mapped(
        &self,
        bounds: &Bounds,
        unix_seconds: i64,
        seen: Option<&Quad>,
    ) -> Result<Map, MapError> {
        if !bounds.valid() {
            return Err(MapError::Bounds);
        }
        let mut offsets = Offsets {
            file: self,
            seconds: unix_seconds,
            held: HashMap::new(),
        };
        let span = bounds.across().max(bounds.north - bounds.south).max(0.05);
        let (cell, longest) = (span / DETAIL, (span / PIECES).max(BESIDE));
        let mut found = Map {
            labels: labels(&mut offsets, bounds, seen),
            ..Map::default()
        };
        #[allow(clippy::cast_precision_loss)]
        let degrees = |value: i64| value as f64 / SCALE;
        for (west, east) in bounds.sides() {
            let shown = [west, bounds.south, east, bounds.north];
            for area in &self.areas {
                if degrees(area.west) > east
                    || degrees(area.east) < west
                    || degrees(area.south) > bounds.north
                    || degrees(area.north) < bounds.south
                {
                    continue;
                }
                let sea = self.names.get(area.zone).is_some_and(|name| at_sea(name));
                let mut rings = Vec::new();
                for ring in &area.rings {
                    let mut ring: Vec<(f64, f64)> = ring
                        .iter()
                        .map(|&(x, y)| (degrees(x), degrees(y)))
                        .collect();
                    if let Some(&first) = ring.first()
                        && ring.last() != Some(&first)
                    {
                        ring.push(first);
                    }
                    let kept = thinned(&ring, cell);
                    // Smaller than a few cells: an islet that the map does not show.
                    if kept.len() <= 3 {
                        continue;
                    }
                    lines(&mut offsets, &ring, &kept, longest, shown, &mut found.lines);
                    if sea {
                        rings.push(
                            kept.iter()
                                .filter_map(|&index| ring.get(index))
                                .filter_map(|&(x, y)| place(x, y))
                                .collect(),
                        );
                    }
                }
                if !rings.is_empty() {
                    found.sea.push(rings);
                }
            }
        }
        Ok(found)
    }

    /// The zones of a turned rectangle at an instant (SPEC-0360).
    ///
    /// # Errors
    ///
    /// [`MapError::Bounds`] for corners that are no convex shape.
    pub fn map_within(&self, corners: &[Position; 4], unix_seconds: i64) -> Result<Map, MapError> {
        let seen = Quad::new(corners).ok_or(MapError::Bounds)?;
        self.mapped(&seen.bounds(), unix_seconds, Some(&seen))
    }

    /// Where a route sailed at `speed` metres a second, leaving at `departure` (ms since 1970
    /// UTC), enters a country's waters with another offset.
    ///
    /// # Errors
    ///
    /// A speed, a route or an arrival that cannot be taken.
    pub fn crossings(
        &self,
        route: &[Position],
        departure: i64,
        speed: f64,
    ) -> Result<Vec<Crossing>, MapError> {
        if !(speed.is_finite() && speed > 0.0) {
            return Err(MapError::Speed);
        }
        let Some(&start) = route.first().filter(|_| route.len() > 1) else {
            return Err(MapError::ShortRoute);
        };
        let legs: Vec<_> = route
            .windows(2)
            .map(|pair| (pair[0], pair[1], rhumb_line::inverse(pair[0], pair[1])))
            .collect();
        let whole: f64 = legs.iter().map(|leg| leg.2.distance.metres()).sum();
        if whole.is_nan() || whole > LONGEST {
            return Err(MapError::LongRoute);
        }
        #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
        let time = |metres: f64| departure.saturating_add((metres / speed * 1000.0) as i64);
        let mut last = self.zone_at(start).to_owned();
        // A speed so low that no calendar has the arrival would be answered with nothing.
        if self.offset(&last, time(whole).div_euclid(1000)).is_none() {
            return Err(MapError::Calendar);
        }
        let mut sailed = 0.0;
        let mut found = Vec::new();
        for (from, to, leg) in legs {
            let length = leg.distance.metres();
            let point = |metres: f64| {
                rhumb_line::direct(from, leg.course, Distance::from_metres(metres)).unwrap_or(to)
            };
            // The country entered at a distance along the leg, when its offset is another.
            let entered = |metres: f64, last: &str| {
                let zone = self.zone_at(point(metres));
                let seconds = time(sailed + metres).div_euclid(1000);
                let before = self.offset(last, seconds)?;
                let after = self.offset(zone, seconds)?;
                (!at_sea(zone) && before != after).then(|| (zone.to_owned(), before, after))
            };
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let strides = (length / STRIDE).ceil() as u32;
            let stride = length / f64::from(strides.max(1));
            for index in 0..strides {
                let (behind, ahead) = (stride * f64::from(index), stride * f64::from(index + 1));
                if entered(ahead, &last).is_none() {
                    // The same time in another country: it is that one that counts from here.
                    let zone = self.zone_at(point(ahead));
                    if !at_sea(zone) {
                        zone.clone_into(&mut last);
                    }
                    continue;
                }
                let (mut low, mut high) = (behind, ahead);
                for _ in 0..HALVINGS {
                    let middle = low.midpoint(high);
                    if entered(middle, &last).is_some() {
                        high = middle;
                    } else {
                        low = middle;
                    }
                }
                if let Some((zone, before, after)) = entered(high, &last) {
                    found.push(Crossing {
                        at: point(high),
                        time: time(sailed + high),
                        zone: zone.clone(),
                        before,
                        after,
                    });
                    last = zone;
                }
            }
            sailed += length;
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests;
