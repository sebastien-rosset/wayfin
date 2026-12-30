//! Fewer points in tracks and routes, keeping their shape (SPEC-0172).

use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

pub use engine_api::LegMethod;
use geodesy::{Distance, Leg, LegKind, Position, geodesic, rhumb_line};

/// The most points of the line that one new leg of [`simplify`] replaces.
pub const MAX_SPAN: usize = 1000;
/// The longest leg of a route that [`simplify`] or [`limit`] makes, in metres (SPEC-0175). A leg
/// that the route already has stays, however long.
pub const MAX_NEW_LEG: f64 = 100_000.0;

/// A point of a line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    /// Where.
    pub position: Position,
    /// When, in milliseconds since 1970-01-01 UTC, if time is to count.
    pub time: Option<i64>,
}

/// Points in order with the legs that join them.
#[derive(Debug, Clone, Copy)]
pub struct Line<'a> {
    /// The points.
    pub points: &'a [Point],
    /// For a route, the method of the leg from each point to the next; `None` for a track, whose
    /// legs are straight.
    pub legs: Option<&'a [LegMethod]>,
}

/// Metres in one radian of latitude, and of longitude at the equator, near enough for a distance
/// that is compared with a tolerance.
const RADIUS: f64 = 6_371_008.8;
/// A route leg shorter than this is one straight piece.
const SHORT: f64 = 2_000.0;
/// The most pieces that one route leg is cut into.
const PIECES: f64 = 1_000.0;
/// A mark nearer than this to a new leg is on it, and no side.
const ON_LEG: f64 = 0.5;
/// A flat map about one end of a leg no longer than [`MAX_NEW_LEG`] gets its length wrong by less
/// than this factor, below [`POLAR`]: at 84° the cosine of the latitude changes by 1.18 over the
/// 0.9° that such a leg can reach.
const STRETCH: f64 = 1.2;
/// Above this latitude, 84°, no leg is ruled out by direction (SPEC-0175): a new leg can reach
/// where the flat map about its end is wrong by more than [`STRETCH`].
const POLAR: f64 = 1.466;
/// Sums of squared errors this close are the same, in square metres.
const TIE: f64 = 1e-6;
/// How far a point may be for the direction to it to rule out later legs.
const NEAR: f64 = 20_000.0;

fn wrapped(angle: f64) -> f64 {
    // Kept as it is within half a turn, so that half a turn east stays east.
    if angle.abs() <= PI {
        angle
    } else {
        angle - TAU * (angle / TAU).round()
    }
}

/// Where `of` is from `from` on a flat map about `from`: metres east and north.
fn offset(from: Position, of: Position) -> (f64, f64) {
    let east = wrapped(of.longitude_radians() - from.longitude_radians());
    let north = of.latitude_radians() - from.latitude_radians();
    (
        east * from.latitude_radians().cos() * RADIUS,
        north * RADIUS,
    )
}

/// The distance from `p` to the piece from `a` to `b`, straight in latitude and longitude.
fn from_piece(p: Position, a: Position, b: Position) -> f64 {
    let (ax, ay) = offset(p, a);
    let east = wrapped(b.longitude_radians() - a.longitude_radians());
    let dx = east * p.latitude_radians().cos() * RADIUS;
    let dy = (b.latitude_radians() - a.latitude_radians()) * RADIUS;
    let square = dx * dx + dy * dy;
    let along = if square > 0.0 {
        (-(ax * dx + ay * dy) / square).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (ax + along * dx).hypot(ay + along * dy)
}

/// The position a part of the way from `a` to `b`.
fn between(a: Position, b: Position, part: f64) -> Position {
    let latitude = a.latitude_radians() + (b.latitude_radians() - a.latitude_radians()) * part;
    let longitude =
        a.longitude_radians() + wrapped(b.longitude_radians() - a.longitude_radians()) * part;
    Position::from_radians(latitude, longitude).unwrap_or(a)
}

/// The places of a leg from its start to its end, both included: its ends for a straight one, and
/// for a route leg enough of them that straight pieces between them follow it.
fn places(from: Position, to: Position, method: Option<LegMethod>) -> Vec<Position> {
    let mut found = vec![from];
    if let Some(method) = method {
        let (length, course) = match method {
            LegMethod::Rhumb => {
                let inverse = rhumb_line::inverse(from, to);
                (inverse.distance.metres(), inverse.course)
            }
            LegMethod::GreatCircle => {
                let inverse = geodesic::inverse(from, to);
                (inverse.distance.metres(), inverse.initial_azimuth)
            }
        };
        if length > SHORT {
            let pieces = (length / SHORT)
                .min(50.0)
                .max(length / 20_000.0)
                .clamp(16.0, PIECES)
                .ceil();
            let pieces = pieces as u32;
            found.extend((1..pieces).filter_map(|piece| {
                let part = f64::from(piece) / f64::from(pieces);
                let along = Distance::from_metres(length * part);
                match method {
                    LegMethod::Rhumb => rhumb_line::direct(from, course, along).ok(),
                    LegMethod::GreatCircle => {
                        geodesic::direct(from, course, along).ok().map(|d| d.end)
                    }
                }
            }));
        }
    }
    found.push(to);
    found
}

/// The most that the direction from a route point to a place of a new leg from it differs, in
/// radians, from the direction to the leg's end, on a flat map about the point. A rhumb line or
/// great circle bends on that map by at most `bend · tan φ / R` a metre, and a curve of length L
/// that bends by at most κ leaves its start within κL/2 of the direction to its end. A rhumb line
/// bends by at most 0.4 and a great circle by at most 1.1 times `tan φ / R`; both are taken larger,
/// and the latitude a degree and a half further from the equator than the point, which is as far
/// as such a leg goes.
fn bend(method: LegMethod, latitude: f64) -> f64 {
    let bend = match method {
        LegMethod::Rhumb => 0.5,
        LegMethod::GreatCircle => 1.5,
    };
    let furthest = (latitude.abs() + 1.5f64.to_radians()).min(POLAR + 0.03);
    bend * furthest.tan() * MAX_NEW_LEG / (2.0 * RADIUS)
}

/// How far a leg that leaves its ends at [`bend`] from the straight line between them, about
/// `length` metres long, can be from that line: a curve that leaves its ends within an angle of it
/// stays within that angle times a quarter of its length, and the angle grows with the length.
fn sag(method: LegMethod, latitude: f64, length: f64) -> f64 {
    bend(method, latitude) * length * length / (4.0 * MAX_NEW_LEG)
}

/// How much more a distance can be on the flat map about `at` than on the one about `of`: the
/// maps differ only in how long a degree of longitude is.
fn apart(of: Position, at: Position) -> f64 {
    let (of, at) = (of.latitude_radians().cos(), at.latitude_radians().cos());
    (of / at).max(at / of).max(1.0)
}

/// The tolerance with the margin for measuring on a flat map about another place.
fn slack(tolerance: f64) -> f64 {
    tolerance * 1.02 + 0.01
}

/// Whether a point this far, on a flat map about the start of a route leg, is too far for any new
/// leg to end there.
fn too_far(distance: f64) -> bool {
    distance > MAX_NEW_LEG * STRETCH
}

/// Whether no new leg of a route can pass within `near` of a point this far from its start. A
/// tolerance as large as a new leg is compared across too far for two flat maps.
fn out_of_reach(distance: f64, near: f64) -> bool {
    near <= MAX_NEW_LEG && distance > (MAX_NEW_LEG + near) * STRETCH
}

/// A line with its legs cut into places.
struct Cut<'a> {
    line: &'a Line<'a>,
    /// Every place of the line in order, the points among them.
    path: Vec<Position>,
    /// Where each point is in `path`.
    at: Vec<usize>,
    /// Whether a search may stop before the last point it could reach; only tests say no.
    early: bool,
    /// Whether the whole line is below [`POLAR`], so that the flat map about one point is near
    /// enough the map about another.
    flat: bool,
}

/// What has been found of one new leg.
#[derive(Clone, Copy)]
enum Known {
    /// A mark or the caller refuses it.
    Refused,
    /// Its largest error is above this.
    Above(f64),
    /// Its largest error and the sum of squares, and it may be used.
    Within(f64, f64),
}

/// The errors of the places that one new leg leaves out.
struct Errors {
    /// The largest, and the point it is at or nearest to.
    worst: f64,
    point: usize,
    /// The sum of the squares of those at points.
    squares: f64,
}

impl<'a> Cut<'a> {
    fn new(line: &'a Line<'a>) -> Self {
        let mut path = Vec::new();
        let mut at = Vec::with_capacity(line.points.len());
        for (i, point) in line.points.iter().enumerate() {
            at.push(path.len());
            match line.points.get(i + 1) {
                Some(next) => {
                    let mut leg = places(point.position, next.position, method(line, i));
                    leg.pop();
                    path.append(&mut leg);
                }
                None => path.push(point.position),
            }
        }
        let flat = path.iter().all(|p| p.latitude_radians().abs() < POLAR);
        Self {
            line,
            path,
            at,
            early: true,
            flat,
        }
    }

    fn position(&self, i: usize) -> Position {
        self.line.points[i].position
    }

    /// The points that stay whatever the tolerance, in order.
    fn forced(&self, keep: &[usize]) -> Vec<usize> {
        let count = self.line.points.len();
        if count == 0 {
            return Vec::new();
        }
        let mut forced: Vec<usize> = keep.iter().copied().filter(|&i| i < count).collect();
        forced.extend([0, count - 1]);
        forced.extend((1..count - 1).filter(|&i| method(self.line, i - 1) != method(self.line, i)));
        forced.sort_unstable();
        forced.dedup();
        forced
    }

    /// The new leg from point `a` to point `b`, as places.
    fn leg(&self, a: usize, b: usize) -> Vec<Position> {
        places(self.position(a), self.position(b), method(self.line, a))
    }

    /// The error of point `m` against the new leg from `a` to `b`.
    fn point_error(&self, a: usize, b: usize, leg: &[Position], m: usize, near: &mut usize) -> f64 {
        let p = self.position(m);
        let shape = from_leg(p, leg, near);
        let times = (
            self.line.points[a].time,
            self.line.points[m].time,
            self.line.points[b].time,
        );
        let (Some(start), Some(time), Some(end)) = times else {
            return shape;
        };
        let whole = end as f64 - start as f64;
        if whole <= 0.0 {
            return shape;
        }
        let part = ((time as f64 - start as f64) / whole).clamp(0.0, 1.0);
        let pieces = leg.len() - 1;
        let along = part * pieces as f64;
        let piece = (along.floor() as usize).min(pieces.saturating_sub(1));
        let there = between(
            leg[piece],
            leg[(piece + 1).min(pieces)],
            along - piece as f64,
        );
        let (east, north) = offset(p, there);
        shape.max(east.hypot(north))
    }

    /// The errors of the new leg from `a` to `b`; `None` as soon as one is above `most`, or the
    /// squares reach `budget`. `first` is a point to try before the others, and takes the one that
    /// failed.
    fn errors(
        &self,
        a: usize,
        b: usize,
        leg: &[Position],
        most: f64,
        budget: f64,
        first: &mut usize,
    ) -> Option<Errors> {
        if *first > a
            && *first < b
            && self.point_error(a, b, leg, *first, &mut {
                (leg.len() - 1) * (self.at[*first] - self.at[a]) / (self.at[b] - self.at[a]).max(1)
            }) > most
        {
            return None;
        }
        let mut found = Errors {
            worst: 0.0,
            point: a + 1,
            squares: 0.0,
        };
        let mut near = 0;
        for k in a..b {
            for place in self.at[k]..self.at[k + 1] {
                let vertex = place == self.at[k];
                if place == self.at[a] {
                    continue;
                }
                let error = if vertex {
                    self.point_error(a, b, leg, k, &mut near)
                } else {
                    from_leg(self.path[place], leg, &mut near)
                };
                // The point itself, or for a place along a leg its end that is left out.
                let point = if vertex || k + 1 == b { k } else { k + 1 };
                if error > most {
                    *first = point.max(a + 1);
                    return None;
                }
                if vertex {
                    found.squares += error * error;
                    if found.squares >= budget {
                        return None;
                    }
                }
                if error > found.worst {
                    found.worst = error;
                    found.point = point.max(a + 1);
                }
            }
        }
        Some(found)
    }

    /// Whether the new leg passes every mark on the side that the part it replaces does.
    fn passes(&self, a: usize, b: usize, leg: &[Position], marks: &[Position]) -> bool {
        marks.iter().all(|&mark| {
            if leg
                .windows(2)
                .any(|p| from_piece(mark, p[0], p[1]) < ON_LEG)
            {
                return false;
            }
            let ring = self.path[self.at[a]..=self.at[b]]
                .iter()
                .chain(leg.iter().rev());
            winding(mark, ring) == 0
        })
    }

    /// Whether the route leg from `a` to `b` would be longer than a new one may be.
    fn too_long(&self, method: LegMethod, a: usize, b: usize) -> bool {
        let (from, to) = (self.position(a), self.position(b));
        let (east, north) = offset(from, to);
        // Most are far shorter, which the flat map tells without measuring.
        if self.flat && east.hypot(north) * STRETCH < MAX_NEW_LEG {
            return false;
        }
        let kind = match method {
            LegMethod::Rhumb => LegKind::RhumbLine,
            LegMethod::GreatCircle => LegKind::Geodesic,
        };
        Leg::new(kind, from, to).length().metres() > MAX_NEW_LEG
    }

    /// Whether the new route leg from `a` to `b` can be refused without cutting it into places,
    /// which takes long: it is too long, or the point `first`, which refused the leg before, is
    /// further from the straight line to its end than the leg can bend towards it.
    fn ruled_out(
        &self,
        method: LegMethod,
        a: usize,
        b: usize,
        first: usize,
        tolerance: f64,
    ) -> bool {
        if self.too_long(method, a, b) {
            return true;
        }
        if !(self.flat && self.early && first > a && first < b) {
            return false;
        }
        let (from, to) = (self.position(a), self.position(b));
        let (east, north) = offset(from, to);
        let sag = sag(method, from.latitude_radians(), east.hypot(north) * STRETCH);
        // The bend is measured on the map about `from`, the distance on the one about the point.
        let point = self.position(first);
        from_piece(point, from, to) > slack(tolerance) + sag * apart(from, point)
    }

    /// The sum of squared errors of the new leg from `a` to `b` if it may be used, `None` if not.
    /// `known` keeps what was found, for another tolerance.
    #[allow(clippy::too_many_arguments)]
    fn judge(
        &self,
        (a, b): (usize, usize),
        tolerance: f64,
        budget: f64,
        first: &mut usize,
        marks: &[Position],
        allowed: &mut dyn FnMut(usize, usize) -> bool,
        known: Option<&mut HashMap<(usize, usize), Known>>,
    ) -> Option<f64> {
        let found = known.as_ref().and_then(|known| known.get(&(a, b)).copied());
        match found {
            Some(Known::Refused) => return None,
            Some(Known::Above(most)) if tolerance <= most => return None,
            Some(Known::Within(worst, squares)) => {
                return (worst <= tolerance).then_some(squares);
            }
            _ => {}
        }
        // A route leg takes long to cut into places. Most that are refused are refused for the
        // point that refused the one before, which the ellipsoid tells from the ends alone. The
        // margin is what the two ways of measuring may differ by.
        if let Some(method) = method(self.line, a)
            && self.ruled_out(method, a, b, *first, tolerance)
        {
            // Too long whatever the tolerance; otherwise only for this one.
            if let Some(known) = known
                && self.too_long(method, a, b)
            {
                known.insert((a, b), Known::Refused);
            }
            return None;
        }
        let leg = self.leg(a, b);
        // Without a memory, errors can stop at the budget; with one, they are taken whole.
        let stop = if known.is_some() {
            f64::INFINITY
        } else {
            budget
        };
        let errors = self.errors(a, b, &leg, tolerance, stop, first);
        let (result, learnt) = match errors {
            None => (None, Known::Above(tolerance)),
            Some(errors) if self.passes(a, b, &leg, marks) && allowed(a, b) => (
                Some(errors.squares),
                Known::Within(errors.worst, errors.squares),
            ),
            Some(_) => (None, Known::Refused),
        };
        if let Some(known) = known {
            known.insert((a, b), learnt);
        }
        result
    }

    /// The fewest points from `from` to `to`, `from` left out.
    fn shortest(
        &self,
        from: usize,
        to: usize,
        tolerance: f64,
        marks: &[Position],
        allowed: &mut dyn FnMut(usize, usize) -> bool,
        mut known: Option<&mut HashMap<(usize, usize), Known>>,
    ) -> Vec<usize> {
        // For each point: the legs that reach it, the sum of squared errors, and the one before.
        let mut best = vec![(usize::MAX, f64::INFINITY, from); to - from + 1];
        best[0] = (0, 0.0, from);
        // Near a pole the flat map about one point is not the one about another.
        let flat = self.early && self.flat;
        let route = method(self.line, from);
        for i in from..to {
            let (count, squares, _) = best[i - from];
            let mut wedge = Wedge::default();
            let mut first = i;
            // How much a new leg of a route can bend away from the straight line to its end.
            let spread = route.map_or(0.0, |method| {
                bend(method, self.position(i).latitude_radians())
            });
            for j in i + 1..=to.min(i + MAX_SPAN) {
                let so_far = best[j - from];
                // As few legs as the best so far only counts if the squares can be smaller.
                let budget = if count + 1 == so_far.0 {
                    so_far.1 - squares - TIE
                } else {
                    f64::INFINITY
                };
                let (east, north) = offset(self.position(i), self.position(j));
                // A point too far for any new leg of a route to reach, told without measuring.
                let distance = east.hypot(north);
                let beyond = route.is_some() && flat && too_far(distance);
                if count < so_far.0 && budget > 0.0 && (j == i + 1 || !beyond) {
                    let new = if j == i + 1 {
                        Some(0.0)
                    } else {
                        let known = known.as_deref_mut();
                        self.judge((i, j), tolerance, budget, &mut first, marks, allowed, known)
                    };
                    if let Some(new) = new {
                        let reached = (count + 1, squares + new, i);
                        if reached.0 < so_far.0 || reached.1 < so_far.1 {
                            best[j - from] = reached;
                        }
                    }
                }
                // No leg from `i` can go on once no direction passes all its points, or once one
                // is further than a new leg of a route reaches.
                if flat {
                    // A point is judged on the map about itself, the directions on this one.
                    let near = slack(tolerance) * apart(self.position(i), self.position(j));
                    if route.is_some() && out_of_reach(distance, near) {
                        break;
                    }
                    if !wedge.narrow(east, north, near, spread) {
                        break;
                    }
                }
            }
        }
        // Back from the end, at most as many steps as there are points.
        let before = |point: usize| (point > from).then(|| best[point - from].2);
        let mut found: Vec<usize> = std::iter::successors(Some(to), |&point| before(point))
            .take(to - from + 1)
            .filter(|&point| point > from)
            .collect();
        found.reverse();
        found
    }
}

/// The directions from a point in which a straight leg passes near enough to the points so far.
#[derive(Default)]
struct Wedge(Option<(f64, f64, f64)>);

impl Wedge {
    /// Takes in a point; false once no direction is left.
    ///
    /// `spread` is how far the direction to a place of a leg may be from the direction to its end.
    fn narrow(&mut self, east: f64, north: f64, tolerance: f64, spread: f64) -> bool {
        let distance = east.hypot(north);
        if distance <= tolerance || distance > NEAR {
            return true;
        }
        let direction = north.atan2(east);
        let half = (tolerance / distance).asin() + spread;
        let (base, low, high) = self.0.unwrap_or((direction, -PI, PI));
        let turned = wrapped(direction - base);
        let (low, high) = (low.max(turned - half), high.min(turned + half));
        self.0 = Some((base, low, high));
        low <= high
    }
}

fn method(line: &Line<'_>, leg: usize) -> Option<LegMethod> {
    line.legs
        .map(|legs| legs.get(leg).copied().unwrap_or_default())
}

/// The distance from `p` to a leg given as places, walking from the piece `near`, which takes the
/// one found. Places come in their order along the line, so the next one is near the last: this
/// looks at a few pieces and not at all of them. It can only find a distance too large, which keeps
/// a point that could have gone and never breaks the bound.
fn from_leg(p: Position, leg: &[Position], near: &mut usize) -> f64 {
    let last = leg.len() - 2;
    let at = |i: usize| from_piece(p, leg[i], leg[i + 1]);
    let mut here = (*near).min(last);
    let mut best = at(here);
    for step in [1isize, -1] {
        let mut i = here;
        while let Some(next) = i.checked_add_signed(step).filter(|&next| next <= last) {
            let distance = at(next);
            if distance > best {
                break;
            }
            (best, here, i) = (distance, next, next);
        }
    }
    *near = here;
    best
}

/// How often the closed ring goes round the mark.
fn winding<'a>(mark: Position, ring: impl Iterator<Item = &'a Position>) -> i64 {
    let mut ring = ring.copied();
    let Some(start) = ring.next() else {
        return 0;
    };
    let place = |p: Position, before: f64| {
        let east = wrapped(p.longitude_radians() - mark.longitude_radians());
        (
            before + wrapped(east - before),
            p.latitude_radians() - mark.latitude_radians(),
        )
    };
    let first = place(start, 0.0);
    let mut last = first;
    let mut turns = 0;
    let mut edge = |(ax, ay): (f64, f64), (bx, by): (f64, f64)| {
        // Positive when the mark, at the origin, is left of the edge.
        let left = ax * by - ay * bx;
        if ay <= 0.0 && by > 0.0 && left > 0.0 {
            turns += 1;
        } else if ay > 0.0 && by <= 0.0 && left < 0.0 {
            turns -= 1;
        }
    };
    for p in ring {
        let next = place(p, last.0);
        edge(last, next);
        last = next;
    }
    edge(last, first);
    turns
}

/// A tolerance as it is used: none, or a number of metres.
fn metres(tolerance: f64) -> f64 {
    if tolerance > 0.0 { tolerance } else { 0.0 }
}

/// For each point, the tolerance in metres below which it is needed; infinite for a kept one.
/// No value is above that of the point it was split from, so that a larger tolerance takes a
/// subset.
pub fn rank(line: &Line<'_>, keep: &[usize]) -> Vec<f64> {
    let cut = Cut::new(line);
    let mut values = vec![0.0; line.points.len()];
    let forced = cut.forced(keep);
    for &i in &forced {
        values[i] = f64::INFINITY;
    }
    let mut work: Vec<(usize, usize, f64)> = forced
        .windows(2)
        .map(|pair| (pair[0], pair[1], f64::INFINITY))
        .collect();
    while let Some((a, b, most)) = work.pop() {
        if b - a < 2 {
            continue;
        }
        let leg = cut.leg(a, b);
        let mut first = a;
        let Some(errors) = cut.errors(a, b, &leg, f64::INFINITY, f64::INFINITY, &mut first) else {
            continue;
        };
        // Nothing to take: every point between is on the leg.
        if errors.worst <= 0.0 {
            continue;
        }
        let split = errors.point.clamp(a + 1, b - 1);
        let value = errors.worst.min(most);
        values[split] = value;
        work.extend([(a, split, value), (split, b, value)]);
    }
    values
}

fn fewest(
    cut: &Cut<'_>,
    forced: &[usize],
    tolerance: f64,
    marks: &[Position],
    allowed: &mut dyn FnMut(usize, usize) -> bool,
    mut known: Option<&mut HashMap<(usize, usize), Known>>,
) -> Vec<usize> {
    let mut kept: Vec<usize> = forced.first().copied().into_iter().collect();
    for pair in forced.windows(2) {
        let known = known.as_deref_mut();
        kept.extend(cut.shortest(pair[0], pair[1], tolerance, marks, allowed, known));
    }
    kept
}

/// The indexes of the fewest points that stay within `tolerance` metres of the line, keeping the
/// points of `keep`, passing `marks` on the same side and using no new leg that `allowed` refuses.
/// Among choices of as few points, the one with the smallest sum of squared errors. A tolerance
/// that is not above 0 is 0.
pub fn simplify(
    line: &Line<'_>,
    tolerance: f64,
    keep: &[usize],
    marks: &[Position],
    allowed: &mut dyn FnMut(usize, usize) -> bool,
) -> Vec<usize> {
    let cut = Cut::new(line);
    fewest(
        &cut,
        &cut.forced(keep),
        metres(tolerance),
        marks,
        allowed,
        None,
    )
}

/// [`simplify`] without stopping early, which the tests compare it with.
#[cfg(test)]
fn exhaustive(
    line: &Line<'_>,
    tolerance: f64,
    keep: &[usize],
    marks: &[Position],
    allowed: &mut dyn FnMut(usize, usize) -> bool,
) -> Vec<usize> {
    let mut cut = Cut::new(line);
    cut.early = false;
    let forced = cut.forced(keep);
    fewest(&cut, &forced, metres(tolerance), marks, allowed, None)
}

/// The points of the smallest tolerance found, within 1% or half a metre, that gives at most
/// `count` of them, with that tolerance; `None` when it cannot be done.
pub fn limit(
    line: &Line<'_>,
    count: usize,
    keep: &[usize],
    marks: &[Position],
    allowed: &mut dyn FnMut(usize, usize) -> bool,
) -> Option<(Vec<usize>, f64)> {
    let cut = Cut::new(line);
    let forced = cut.forced(keep);
    if forced.len() > count {
        return None;
    }
    // One leg is judged at many tolerances, and need be measured only once.
    let mut known = HashMap::new();
    let mut at = |tolerance| fewest(&cut, &forced, tolerance, marks, allowed, Some(&mut known));
    let kept = at(0.0);
    if kept.len() <= count {
        return Some((kept, 0.0));
    }
    // Upwards from small, because a search at a large tolerance takes longer. Sixteen steps of
    // four pass the distance between any two places, after which what is left cannot go.
    let (mut low, mut high) = (0.0, 1.0);
    let mut kept = at(high);
    for _ in 0..16 {
        if kept.len() <= count {
            break;
        }
        low = high;
        high *= 4.0;
        kept = at(high);
    }
    if kept.len() > count {
        return None;
    }
    for _ in 0..64 {
        if high - low <= (high * 0.01).max(0.5) {
            break;
        }
        let middle = f64::midpoint(low, high);
        let found = at(middle);
        if found.len() <= count {
            high = middle;
            kept = found;
        } else {
            low = middle;
        }
    }
    Some((kept, high))
}

#[cfg(test)]
mod tests;
