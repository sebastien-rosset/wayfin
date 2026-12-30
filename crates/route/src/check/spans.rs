//! What of a bridge its spans cover (SPEC-0209).
//!
//! The bridge is looked at within `within` of a leg, in the leg's own frame: `u` along it and `v`
//! across it. Where the spans do not cover all of it there, the bridge stands.

use chart::model::{Class, Value};
use chart::pieces::{Point, Shape};
use chart::plane::{Plane, Xy};
use chart::query::Stored;
use chart::record::Record;

/// The names of the features that are a bridge's spans.
const SPANS: [&str; 2] = ["SpanFixed", "SpanOpening"];

/// The widest gap that is taken as a join, in metres.
const JOIN: f64 = 0.05;

/// Two places across the leg that are nearer than this are one, in metres.
const SAME: f64 = 1e-6;

/// How far off a bridge drawn as a line a span's line still runs along it, in metres.
const ALONG: f64 = 1.0;

/// The most spans of a bridge.
const MOST_SPANS: usize = 64;

/// The most sides of the areas near a leg, and across it.
const MOST_NEAR: usize = 128;
const MOST_ACROSS: usize = 1024;

/// The shapes of the spans of a bridge that charts no clearance of its own: empty for any other
/// feature, and for a bridge of more spans than are judged.
pub(crate) fn spans_of<'a>(bridge: &Stored<'_>, features: &[Stored<'a>]) -> Vec<&'a Shape> {
    let values = &bridge.record.values;
    if bridge.class != Class::Bridge
        || &*bridge.record.name != "Bridge"
        || values.vertical_clearance != Value::Absent
        || values.closed_clearance != Value::Absent
    {
        return Vec::new();
    }
    let links = |from: &Record, to: &Record| from.links.iter().any(|link| link.target == to.id);
    let shapes: Vec<&Shape> = features
        .iter()
        .filter(|span| {
            SPANS.contains(&&*span.record.name)
                && span.cell == bridge.cell
                && (links(bridge.record, span.record) || links(span.record, bridge.record))
        })
        .flat_map(|span| span.pieces)
        .map(|piece| &piece.shape)
        .take(MOST_SPANS + 1)
        .collect();
    if shapes.len() > MOST_SPANS {
        Vec::new()
    } else {
        shapes
    }
}

/// A side in the frame of the leg.
type Side = (Xy, Xy);

/// The sides of the rings, in the frame that `turned` gives.
fn sides(rings: &[Vec<Point>], plane: &Plane, turned: &impl Fn(Xy) -> Xy) -> Vec<Side> {
    rings
        .iter()
        .flat_map(|ring| ring.iter().zip(ring.iter().cycle().skip(1)))
        .map(|(&from, &to)| {
            let (from, to) = plane.edge(from, to);
            (turned(from), turned(to))
        })
        .collect()
}

/// The frame whose `u` runs from `from` towards `to`.
fn frame(from: Xy, to: Xy) -> impl Fn(Xy) -> Xy {
    let length = (to.x - from.x).hypot(to.y - from.y);
    let (x, y) = if length > 0.0 {
        ((to.x - from.x) / length, (to.y - from.y) / length)
    } else {
        (1.0, 0.0)
    };
    move |at: Xy| {
        let (dx, dy) = (at.x - from.x, at.y - from.y);
        Xy {
            x: dx * x + dy * y,
            y: dy * x - dx * y,
        }
    }
}

/// The stretches of the line `v` that are inside the area of the sides.
fn inside(area: &[Side], v: f64) -> Vec<(f64, f64)> {
    let mut cuts: Vec<f64> = area
        .iter()
        .filter(|(p, q)| (p.y > v) != (q.y > v))
        .map(|(p, q)| p.x + (v - p.y) / (q.y - p.y) * (q.x - p.x))
        .collect();
    cuts.sort_by(f64::total_cmp);
    let (pairs, _) = cuts.as_chunks::<2>();
    pairs.iter().map(|&[from, to]| (from, to)).collect()
}

/// Whether the stretches leave more than a join of `from` to `to` open.
fn gap(mut covered: Vec<(f64, f64)>, from: f64, to: f64) -> bool {
    covered.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut reached = from;
    for (start, end) in covered {
        if start > reached + JOIN {
            break;
        }
        reached = reached.max(end);
    }
    to - reached > JOIN
}

/// The `v` where two sides cross, if they do.
fn crossing_v((a, b): Side, (c, d): Side) -> Option<f64> {
    let (r, s) = ((b.x - a.x, b.y - a.y), (d.x - c.x, d.y - c.y));
    let turn = r.0 * s.1 - r.1 * s.0;
    let t = ((c.x - a.x) * s.1 - (c.y - a.y) * s.0) / turn;
    let other = ((c.x - a.x) * r.1 - (c.y - a.y) * r.0) / turn;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&other)).then_some(a.y + t * r.1)
}

/// Whether some of the area within `within` of the leg of `length` is in no area of the spans.
///
/// Between two `v` where a side ends or two sides cross, every line along the leg meets the same
/// sides in the same order, so one line of each such strip sees all there is.
fn area_open(bridge: &[Side], spans: &[Vec<Side>], length: f64, within: f64) -> bool {
    let (start, end) = (-within, length + within);
    // Only a side that reaches across the leg's width can meet a line along it.
    let across = |area: &[Side]| -> Vec<Side> {
        area.iter()
            .filter(|(p, q)| p.y.min(q.y) <= within && p.y.max(q.y) >= -within)
            .copied()
            .collect()
    };
    let bridge = across(bridge);
    let spans: Vec<Vec<Side>> = spans.iter().map(|span| across(span)).collect();
    let all = || bridge.iter().chain(spans.iter().flatten());
    let near: Vec<Side> = all()
        .filter(|(p, q)| p.x.min(q.x) <= end && p.x.max(q.x) >= start)
        .copied()
        .collect();
    if near.len() > MOST_NEAR || all().count() > MOST_ACROSS {
        return true;
    }
    // Where what the lines meet can change: a side's end, two sides crossing, and a side passing
    // an end of the leg's width.
    let mut turns = vec![-within, within];
    for (i, &side) in near.iter().enumerate() {
        let (p, q) = side;
        turns.extend([p.y, q.y]);
        turns.extend(
            [start, end]
                .into_iter()
                .filter(|u| (p.x < *u) != (q.x < *u))
                .map(|u| p.y + (u - p.x) / (q.x - p.x) * (q.y - p.y)),
        );
        turns.extend(
            near.iter()
                .skip(i + 1)
                .filter_map(|&other| crossing_v(side, other)),
        );
    }
    turns.retain(|v| v.abs() <= within);
    turns.sort_by(f64::total_cmp);
    turns.windows(2).any(|pair| match pair {
        // A strip of no height is two turns at one place.
        &[low, high] if high - low > SAME => {
            let v = f64::midpoint(low, high);
            let covered: Vec<(f64, f64)> = spans.iter().flat_map(|span| inside(span, v)).collect();
            inside(&bridge, v)
                .into_iter()
                .map(|(from, to)| (from.max(start), to.min(end)))
                .any(|(from, to)| to - from > JOIN && gap(covered.clone(), from, to))
        }
        _ => false,
    })
}

/// The part of the side from `p` to `q`, as parts of its length from 0 to 1, within the box.
fn clipped(p: Xy, q: Xy, low: Xy, high: Xy) -> Option<(f64, f64)> {
    let (mut first, mut last) = (0.0_f64, 1.0_f64);
    for (at, step, least, most) in [
        (p.x, q.x - p.x, low.x, high.x),
        (p.y, q.y - p.y, low.y, high.y),
    ] {
        if step.abs() > 0.0 {
            let (one, other) = ((least - at) / step, (most - at) / step);
            first = first.max(one.min(other));
            last = last.min(one.max(other));
        } else if at < least || at > most {
            return None;
        }
    }
    (first <= last).then_some((first, last))
}

/// Whether some of the line within `within` of the leg of `length` is under no span.
fn line_open(
    line: &[Point],
    spans: &[&Shape],
    plane: &Plane,
    leg: &impl Fn(Xy) -> Xy,
    length: f64,
    within: f64,
) -> bool {
    let low = Xy {
        x: -within,
        y: -within,
    };
    let high = Xy {
        x: length + within,
        y: within,
    };
    let mut work = 0_usize;
    line.windows(2).any(|pair| {
        let &[from, to] = pair else {
            return false;
        };
        let (from, to) = plane.edge(from, to);
        let Some((first, last)) = clipped(leg(from), leg(to), low, high) else {
            return false;
        };
        // The frame of this side of the bridge: what covers it is on its line `v` of 0.
        let side = frame(from, to);
        let long = (to.x - from.x).hypot(to.y - from.y);
        let (first, last) = (first * long, last * long);
        let mut covered = Vec::new();
        for span in spans {
            match span {
                Shape::Area(rings) => {
                    let area = sides(rings, plane, &side);
                    work += area.len();
                    covered.extend(inside(&area, 0.0));
                }
                Shape::Line(span) => {
                    work += span.len();
                    covered.extend(span.windows(2).filter_map(|pair| {
                        let &[p, q] = pair else {
                            return None;
                        };
                        let (p, q) = plane.edge(p, q);
                        let (p, q) = (side(p), side(q));
                        (p.y.abs() <= ALONG && q.y.abs() <= ALONG)
                            .then(|| (p.x.min(q.x), p.x.max(q.x)))
                    }));
                }
                Shape::Point(_) | Shape::Soundings(_) => {}
            }
        }
        let touched = covered
            .iter()
            .any(|&(start, end)| start <= last + JOIN && end >= first - JOIN);
        work > MOST_ACROSS * MOST_SPANS || !touched || gap(covered, first, last)
    })
}

/// Whether some of the bridge within `within` of the leg from `a` to `b` has no span over it.
pub(crate) fn open_beside_spans(
    plane: &Plane,
    bridge: &Shape,
    spans: &[&Shape],
    a: Xy,
    b: Xy,
    within: f64,
) -> bool {
    let leg = frame(a, b);
    let length = (b.x - a.x).hypot(b.y - a.y);
    match bridge {
        Shape::Area(rings) => {
            let areas: Vec<Vec<Side>> = spans
                .iter()
                .filter_map(|span| match span {
                    Shape::Area(rings) => Some(sides(rings, plane, &leg)),
                    _ => None,
                })
                .collect();
            area_open(&sides(rings, plane, &leg), &areas, length, within)
        }
        Shape::Line(line) if line.len() > 1 => line_open(line, spans, plane, &leg, length, within),
        _ => true,
    }
}
