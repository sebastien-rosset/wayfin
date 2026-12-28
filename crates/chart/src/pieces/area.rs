//! Cutting areas along parallels and meridians, and whether a place is in one.
//!
//! The work is done in a frame whose longitudes run on past 180°, and each part is brought back
//! into one turn at the end.

use std::collections::BTreeMap;

use super::{AREA_POSITIONS, HALF_TURN, Point};

/// A position whose longitude may be beyond one turn.
type At = [i64; 2];
type Ring = Vec<At>;

const HALF: i64 = HALF_TURN as i64;
const TURN: i64 = 2 * HALF;
/// The parts of an area hold at most this many times its positions.
const GROWTH: usize = 4;
/// The most cuts one inside another.
const DEPTH: u32 = 48;

/// Whether the place is in the area of the rings or on its edge: inside an odd number of them,
/// or on any.
#[must_use]
pub fn covers(rings: &[Vec<Point>], at: Point) -> bool {
    let (x, y) = (i128::from(at.longitude), i128::from(at.latitude));
    let mut inside = false;
    for ring in rings {
        for (i, a) in ring.iter().enumerate() {
            let b = ring[(i + 1) % ring.len()];
            let (ax, ay) = (i128::from(a.longitude), i128::from(a.latitude));
            let (bx, by) = (i128::from(b.longitude), i128::from(b.latitude));
            let cross = (bx - ax) * (y - ay) - (by - ay) * (x - ax);
            if cross == 0
                && (ax.min(bx)..=ax.max(bx)).contains(&x)
                && (ay.min(by)..=ay.max(by)).contains(&y)
            {
                return true;
            }
            // A ray to the east crosses the edge.
            if (ay > y) != (by > y) && (cross > 0) == (by > ay) {
                inside = !inside;
            }
        }
    }
    inside
}

/// The ring with longitudes that do not jump at 180°. A ring that goes round the earth is as it
/// was.
fn unwrapped(ring: &[Point]) -> Ring {
    let plain: Ring = ring
        .iter()
        .map(|p| [i64::from(p.longitude), i64::from(p.latitude)])
        .collect();
    let mut run = plain.clone();
    for i in 1..run.len() {
        let step = (plain[i][0] - plain[i - 1][0] + HALF).rem_euclid(TURN) - HALF;
        run[i][0] = run[i - 1][0] + step;
    }
    let (Some(first), Some(last)) = (run.first(), run.last()) else {
        return run;
    };
    let span = bounds(std::slice::from_ref(&run));
    if (first[0] - last[0]).abs() > HALF || span[1] - span[0] > TURN {
        plain
    } else {
        run
    }
}

/// West, east, south and north of the rings.
fn bounds(rings: &[Ring]) -> [i64; 4] {
    rings
        .iter()
        .flatten()
        .fold([i64::MAX, i64::MIN, i64::MAX, i64::MIN], |b, p| {
            [
                b[0].min(p[0]),
                b[1].max(p[0]),
                b[2].min(p[1]),
                b[3].max(p[1]),
            ]
        })
}

/// The part of a ring on one side of a line: `axis` 0 is a meridian, 1 a parallel.
fn clip(ring: &[At], axis: usize, line: i64, low: bool) -> Ring {
    let inside = |p: At| {
        if low {
            p[axis] <= line
        } else {
            p[axis] >= line
        }
    };
    let mut out = Ring::new();
    for (i, &a) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        if inside(a) && out.last() != Some(&a) {
            out.push(a);
        }
        if inside(a) != inside(b) {
            let part = (line - a[axis]) as f64 / (b[axis] - a[axis]) as f64;
            let other = 1 - axis;
            let mut cut = [line; 2];
            cut[other] = a[other] + (part * (b[other] - a[other]) as f64).round() as i64;
            if out.last() != Some(&cut) {
                out.push(cut);
            }
        }
    }
    if out.len() > 1 && out.first() == out.last() {
        out.pop();
    }
    out
}

/// Twice the area of a ring, without its sign.
fn twice_area(ring: &[At]) -> i128 {
    let mut sum = 0_i128;
    for (i, a) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        sum += i128::from(a[0]) * i128::from(b[1]) - i128::from(b[0]) * i128::from(a[1]);
    }
    sum.abs()
}

/// The rings of what is on one side of a line, by the rule that a place is in the area when it is
/// inside an odd number of rings.
///
/// Each ring is clipped by itself, which leaves it running along the line, also where there is no
/// area: across the gap between two arms, or over a hole and the ring around it. So what runs
/// along the line is taken together: a stretch gone over an even number of times is no boundary.
/// What is left is put together into rings again.
fn side(rings: &[Ring], axis: usize, line: i64, low: bool) -> Vec<Ring> {
    let other = 1 - axis;
    let mut edges: Vec<(At, At)> = Vec::new();
    let mut ends = Vec::new();
    for ring in rings {
        let ring = clip(ring, axis, line, low);
        for (i, &a) in ring.iter().enumerate() {
            let b = ring[(i + 1) % ring.len()];
            if a[axis] == line && b[axis] == line {
                ends.extend([a[other], b[other]]);
            } else {
                edges.push((a, b));
            }
        }
    }
    // The stretches gone over an odd number of times lie between every other place where an
    // odd number of edges end.
    ends.sort_unstable();
    let mut odd: Vec<i64> = Vec::new();
    for end in ends {
        if odd.last() == Some(&end) {
            odd.pop();
        } else {
            odd.push(end);
        }
    }
    let on = |v| {
        let mut at = [line; 2];
        at[other] = v;
        at
    };
    edges.extend(odd.as_chunks::<2>().0.iter().map(|&[a, b]| (on(a), on(b))));
    stitch(&edges)
}

/// The edges as closed rings. An even number of them end at every place. Rings of no area are
/// left out.
fn stitch(edges: &[(At, At)]) -> Vec<Ring> {
    let mut at: BTreeMap<At, Vec<usize>> = BTreeMap::new();
    for (i, &(a, b)) in edges.iter().enumerate() {
        at.entry(a).or_default().push(i);
        at.entry(b).or_default().push(i);
    }
    let mut used = vec![false; edges.len()];
    let mut rings = Vec::new();
    for (first, &(start, mut end)) in edges.iter().enumerate() {
        if std::mem::replace(&mut used[first], true) {
            continue;
        }
        let mut ring = vec![start];
        while end != start {
            ring.push(end);
            let next = at
                .get_mut(&end)
                .and_then(|here| std::iter::from_fn(|| here.pop()).find(|&i| !used[i]));
            let Some(next) = next else {
                break;
            };
            used[next] = true;
            let (a, b) = edges[next];
            end = if a == end { b } else { a };
        }
        if ring.len() >= 3 && twice_area(&ring) > 0 {
            rings.push(ring);
        }
    }
    rings
}

fn size(rings: &[Ring]) -> usize {
    rings.iter().map(Vec::len).sum()
}

/// Where to cut across `axis`: at the middle position, or half way when that is at an end.
fn line(rings: &[Ring], axis: usize, from: i64, to: i64) -> i64 {
    let mut all: Vec<i64> = rings.iter().flatten().map(|p| p[axis]).collect();
    let middle = all.len() / 2;
    let median = *all.select_nth_unstable(middle).1;
    if median > from && median < to {
        median
    } else {
        from + (to - from) / 2
    }
}

/// Cuts until each part has at most [`AREA_POSITIONS`], as far as that keeps the parts within
/// [`GROWTH`] times the positions.
fn split(rings: Vec<Ring>, room: &mut usize, out: &mut Vec<Vec<Ring>>) {
    let mut waiting = vec![(rings, 0)];
    // Each cut leaves fewer positions on both sides, so there are fewer cuts than positions. The
    // count holds that even if the test of it were wrong.
    let mut cuts = GROWTH * size(&waiting[0].0);
    while let Some((rings, depth)) = waiting.pop() {
        let count = size(&rings);
        let b = bounds(&rings);
        let axis = usize::from(b[1] - b[0] < b[3] - b[2]);
        let (from, to) = (b[2 * axis], b[2 * axis + 1]);
        if count <= AREA_POSITIONS || depth >= DEPTH || to - from <= 1 || cuts == 0 {
            out.push(rings);
            continue;
        }
        cuts -= 1;
        let line = line(&rings, axis, from, to);
        let low = side(&rings, axis, line, true);
        let high = side(&rings, axis, line, false);
        let more = (size(&low) + size(&high)).saturating_sub(count);
        if size(&low) >= count || size(&high) >= count || more > *room {
            out.push(rings);
            continue;
        }
        *room -= more;
        for part in [high, low] {
            if !part.is_empty() {
                waiting.push((part, depth + 1));
            }
        }
    }
}

/// The area as parts that cover what it covers, a place being in a part when [`covers`] says so of
/// its rings, which may be more than one outer ring. Each has
/// at most [`AREA_POSITIONS`] where that can be done, none crosses 180°, and together they have at
/// most four times the positions of the area.
#[must_use]
pub fn cut_area(rings: Vec<Vec<Point>>) -> Vec<Vec<Vec<Point>>> {
    // An area needs its outer ring; a hole without positions is no hole.
    if rings.first().is_none_or(Vec::is_empty) {
        return Vec::new();
    }
    let mut frame: Vec<Ring> = rings
        .iter()
        .filter(|ring| !ring.is_empty())
        .map(|r| unwrapped(r))
        .collect();
    let outer = &frame[0];
    let centre = {
        let b = bounds(std::slice::from_ref(outer));
        b[0] / 2 + b[1] / 2
    };
    // Holes in the same turn as the outer ring.
    for hole in &mut frame[1..] {
        let b = bounds(std::slice::from_ref(hole));
        let turns = (centre - (b[0] / 2 + b[1] / 2) + HALF).div_euclid(TURN);
        for p in hole {
            p[0] += turns * TURN;
        }
    }
    let b = bounds(&frame);
    let most = GROWTH * size(&frame);
    let mut turns = Vec::new();
    if b[0] >= -HALF && b[1] <= HALF {
        turns.push(frame);
    } else {
        // One part for each turn the area is in, brought back into the first.
        for turn in (b[0] + HALF).div_euclid(TURN)..=(b[1] + HALF).div_euclid(TURN) {
            let start = turn * TURN - HALF;
            let after = side(&frame, 0, start, false);
            let mut part = side(&after, 0, start + TURN, true);
            if !part.is_empty() {
                for p in part.iter_mut().flatten() {
                    p[0] -= turn * TURN;
                }
                turns.push(part);
            }
        }
    }
    let mut room = most.saturating_sub(turns.iter().map(|rings| size(rings)).sum());
    let mut parts = Vec::new();
    for rings in turns {
        split(rings, &mut room, &mut parts);
    }
    parts
        .into_iter()
        .map(|rings| {
            rings
                .into_iter()
                .map(|r| r.into_iter().map(point).collect())
                .collect()
        })
        .collect()
}

/// Back to units, which a position within one turn fits.
fn point(at: At) -> Point {
    let unit = |v: i64| i32::try_from(v.clamp(-HALF, HALF)).unwrap_or(HALF_TURN);
    Point {
        longitude: unit(at[0]),
        latitude: unit(at[1]),
    }
}
