//! The time zones as a map, the next change of a clock and the changes along a route
//! (SPEC-0317).

use std::collections::HashMap;

use engine_api::{Area, Position, ZoneChange, ZoneCrossing, ZoneLabel, ZoneMap, ZoneMapError};
use geodesy::rhumb_line;
use geodesy::{Distance, Position as Place};
use timezones::ZoneFile;

/// The parts of the larger side of an area below which its outlines are not told apart: about a
/// pixel of a screen that wide.
const DETAIL: f64 = 1_000.0;
/// How far to each side of an outline the zones are compared, in degrees: about a kilometre.
const BESIDE: f64 = 0.01;
/// The longest piece of an outline that is judged as one, in parts of the larger side of the area.
const PIECES: f64 = 100.0;
/// The places across and down an area that are looked at for labels.
const COLUMNS: u32 = 24;
const ROWS: u32 = 16;
/// The fewest places of a part that has a label, where there is more than one part.
const LABELLED: usize = 3;
/// How far apart a route is looked at, and how near a change of zone is found, in metres.
const STRIDE: f64 = 2_000.0;
const NEAR: f64 = 100.0;
/// The longest route, in metres: one and a quarter times round the world.
const LONGEST: f64 = 50_000_000.0;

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
        let Some(position) = place(wrapped(longitude), latitude) else {
            return 0;
        };
        let file = self.file;
        self.of(file.zone_at(position))
    }
}

/// The outline of a ring with one point for each cell of a grid that it passes through: the places
/// of those points in the ring, which closes on itself.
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
    // The last point closes it.
    if let Some(last) = ring.len().checked_sub(1)
        && out.last() != Some(&last)
    {
        out.push(last);
    }
    out
}

/// The parts of an area on each side of the meridian.
fn boxes(area: &Area) -> Vec<(f64, f64)> {
    if area.west <= area.east {
        vec![(area.west, area.east)]
    } else {
        vec![(area.west, 180.0), (-180.0, area.east)]
    }
}

fn across(area: &Area) -> f64 {
    if area.west <= area.east {
        area.east - area.west
    } else {
        area.east - area.west + 360.0
    }
}

/// The time zones of an area at an instant.
pub(crate) fn map(file: &ZoneFile, area: &Area, at: i64) -> Result<ZoneMap, ZoneMapError> {
    let valid = [area.south, area.north, area.west, area.east]
        .iter()
        .all(|value| value.is_finite())
        && area.south <= area.north
        && area.south >= -90.0
        && area.north <= 90.0
        && area.west.abs() <= 180.0
        && area.east.abs() <= 180.0;
    if !valid {
        return Err(ZoneMapError::BadRequest("that is no area".to_owned()));
    }
    let mut offsets = Offsets {
        file,
        seconds: at.div_euclid(1000),
        held: HashMap::new(),
    };
    let span = across(area).max(area.north - area.south).max(0.05);
    let (cell, longest) = (span / DETAIL, (span / PIECES).max(BESIDE));
    let mut found = ZoneMap {
        credit: file.attribution().to_owned(),
        labels: labels(&mut offsets, area),
        ..ZoneMap::default()
    };
    for (west, east) in boxes(area) {
        for polygon in file.polygons_in(area.south, area.north, west, east) {
            let mut sea = Vec::new();
            for ring in &polygon.rings {
                let mut ring = ring.clone();
                if let Some(&first) = ring.first()
                    && ring.last() != Some(&first)
                {
                    ring.push(first);
                }
                let kept = thinned(&ring, cell);
                if kept.len() <= 3 {
                    continue;
                }
                let seen = |a: (f64, f64), b: (f64, f64)| {
                    a.0.max(b.0) >= west
                        && a.0.min(b.0) <= east
                        && a.1.max(b.1) >= area.south
                        && a.1.min(b.1) <= area.north
                };
                lines(&mut offsets, &ring, &kept, longest, &seen, &mut found.lines);
                if at_sea(polygon.zone) {
                    sea.push(
                        kept.iter()
                            .filter_map(|&index| ring.get(index))
                            .filter_map(|&(x, y)| place(x, y))
                            .collect(),
                    );
                }
            }
            if !sea.is_empty() {
                found.sea.push(sea);
            }
        }
    }
    Ok(found)
}

/// Adds the stretches of the outline of a ring across which the offset differs. What is drawn is
/// the outline; where the sides are compared is on the ring itself, since an outline strays from
/// it by more than the distance to a side.
fn lines(
    offsets: &mut Offsets<'_>,
    ring: &[(f64, f64)],
    kept: &[usize],
    longest: f64,
    seen: &impl Fn((f64, f64), (f64, f64)) -> bool,
    out: &mut Vec<Vec<Position>>,
) {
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
        let length = dx.hypot(dy);
        if !seen(a, b) || length == 0.0 {
            end(&mut run);
            continue;
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let pieces = (length / longest).ceil().clamp(1.0, 4_000.0) as u32;
        let along = |piece: f64| {
            let share = piece / f64::from(pieces);
            (a.0 + dx * share, a.1 + dy * share)
        };
        for piece in 0..pieces {
            let from = along(f64::from(piece));
            let to = along(f64::from(piece) + 1.0);
            // The point of the ring that stands for the middle of the piece.
            #[allow(clippy::cast_precision_loss)]
            let place_in_ring =
                (f64::from(piece) + 0.5) / f64::from(pieces) * (last - first) as f64;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let segment = first + place_in_ring.floor() as usize;
            let differs = seen(from, to)
                && match (ring.get(segment), ring.get(segment + 1)) {
                    (Some(&c), Some(&d)) => sides_differ(offsets, c, d, place_in_ring.fract()),
                    _ => false,
                };
            if !differs {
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

/// Whether the offset differs beside a segment of a ring, at a share of the way along it.
fn sides_differ(offsets: &mut Offsets<'_>, a: (f64, f64), b: (f64, f64), share: f64) -> bool {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx.hypot(dy);
    if length == 0.0 {
        return false;
    }
    let middle = (a.0 + dx * share, a.1 + dy * share);
    let (nx, ny) = (-dy / length * BESIDE, dx / length * BESIDE);
    offsets.at(middle.0 + nx, middle.1 + ny) != offsets.at(middle.0 - nx, middle.1 - ny)
}

/// One label for each connected part of the places with one offset, on land or at sea.
fn labels(offsets: &mut Offsets<'_>, area: &Area) -> Vec<ZoneLabel> {
    let (width, height) = (across(area), area.north - area.south);
    let mut places = Vec::new();
    for row in 0..ROWS {
        for column in 0..COLUMNS {
            let longitude =
                wrapped(area.west + width * (f64::from(column) + 0.5) / f64::from(COLUMNS));
            let latitude = area.south + height * (f64::from(row) + 0.5) / f64::from(ROWS);
            let Some(position) = place(longitude, latitude) else {
                continue;
            };
            let zone = offsets.file.zone_at(position).to_owned();
            let offset = offsets.of(&zone);
            places.push(ZoneLabel {
                at: position,
                sea: at_sea(&zone),
                zone,
                offset,
            });
        }
    }
    let (columns, rows) = (COLUMNS as usize, ROWS as usize);
    let mut taken = vec![false; places.len()];
    let mut parts: Vec<Vec<usize>> = Vec::new();
    for start in 0..places.len() {
        if taken[start] {
            continue;
        }
        taken[start] = true;
        let (offset, sea) = (places[start].offset, places[start].sea);
        let mut part = vec![start];
        let mut next = 0;
        while let Some(&index) = part.get(next) {
            next += 1;
            let (column, row) = (index % columns, index / columns);
            let beside = [
                (column > 0).then(|| index - 1),
                (column + 1 < columns).then(|| index + 1),
                (row > 0).then(|| index - columns),
                (row + 1 < rows).then(|| index + columns),
            ];
            for other in beside.into_iter().flatten() {
                let same = places
                    .get(other)
                    .is_some_and(|place| place.offset == offset && place.sea == sea);
                if same && !taken[other] {
                    taken[other] = true;
                    part.push(other);
                }
            }
        }
        parts.push(part);
    }
    let alone = parts.len() == 1;
    parts
        .into_iter()
        .filter(|part| alone || part.len() >= LABELLED)
        .filter_map(|part| {
            #[allow(clippy::cast_precision_loss)]
            let count = part.len() as f64;
            let grid = |index: usize| {
                #[allow(clippy::cast_precision_loss)]
                let at = ((index % columns) as f64, (index / columns) as f64);
                at
            };
            let middle = part
                .iter()
                .map(|&index| grid(index))
                .fold((0.0, 0.0), |sum: (f64, f64), at| {
                    (sum.0 + at.0 / count, sum.1 + at.1 / count)
                });
            let away = |index: usize| {
                let at = grid(index);
                (at.0 - middle.0).hypot(at.1 - middle.1)
            };
            let nearest = part
                .into_iter()
                .min_by(|&a, &b| away(a).total_cmp(&away(b)))?;
            places.get(nearest).cloned()
        })
        .collect()
}

/// The next change of the offset at a place after an instant.
pub(crate) fn next_change(file: &ZoneFile, position: Position, at: i64) -> Option<ZoneChange> {
    let zone = file.zone_at(position);
    let seconds = at.div_euclid(1000);
    let before = file.offset(zone, seconds)?;
    let (time, after) = file.next_change(zone, seconds)?;
    Some(ZoneChange {
        time: time.saturating_mul(1000),
        before,
        after,
    })
}

/// Where a route sailed at `speed` enters a country's waters with another offset.
pub(crate) fn crossings(
    file: &ZoneFile,
    route: &[Position],
    departure: i64,
    speed: f64,
) -> Result<Vec<ZoneCrossing>, ZoneMapError> {
    let bad = |why: &str| ZoneMapError::BadRequest(why.to_owned());
    if !(speed.is_finite() && speed > 0.0) {
        return Err(bad("a speed is above zero"));
    }
    let Some(&start) = route.first().filter(|_| route.len() > 1) else {
        return Err(bad("a route has two positions at least"));
    };
    let mut last = file.zone_at(start).to_owned();
    let whole: f64 = route
        .windows(2)
        .map(|pair| rhumb_line::inverse(pair[0], pair[1]).distance.metres())
        .sum();
    if whole.is_nan() || whole > LONGEST {
        return Err(bad("the route is too long"));
    }
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    let time = |metres: f64| departure.saturating_add((metres / speed * 1000.0) as i64);
    // A speed so low that no calendar has the arrival would be answered with nothing.
    if file.offset(&last, time(whole).div_euclid(1000)).is_none() {
        return Err(bad("the route ends beyond the calendar"));
    }
    let mut sailed = 0.0;
    let mut found = Vec::new();
    for pair in route.windows(2) {
        let [from, to]: [Place; 2] = [pair[0], pair[1]];
        let leg = rhumb_line::inverse(from, to);
        let length = leg.distance.metres();
        let point = |metres: f64| {
            rhumb_line::direct(from, leg.course, Distance::from_metres(metres)).unwrap_or(to)
        };
        // The offset of the country entered at a distance along the leg, when it is another.
        let entered = |metres: f64, last: &str| {
            let zone = file.zone_at(point(metres));
            let seconds = time(sailed + metres).div_euclid(1000);
            let before = file.offset(last, seconds)?;
            let after = file.offset(zone, seconds)?;
            (!at_sea(zone) && before != after).then(|| (zone.to_owned(), before, after))
        };
        let mut behind = 0.0;
        while behind < length {
            let ahead = (behind + STRIDE).min(length);
            if entered(ahead, &last).is_some() {
                let (mut low, mut high) = (behind, ahead);
                while high - low > NEAR {
                    let middle = low.midpoint(high);
                    if entered(middle, &last).is_some() {
                        high = middle;
                    } else {
                        low = middle;
                    }
                }
                if let Some((zone, before, after)) = entered(high, &last) {
                    found.push(ZoneCrossing {
                        at: point(high),
                        time: time(sailed + high),
                        zone: zone.clone(),
                        before,
                        after,
                    });
                    last = zone;
                }
            } else {
                // The same time in another country: it is that one that counts from here.
                let zone = file.zone_at(point(ahead));
                if !at_sea(zone) {
                    zone.clone_into(&mut last);
                }
            }
            behind = ahead;
        }
        sailed += length;
    }
    Ok(found)
}
