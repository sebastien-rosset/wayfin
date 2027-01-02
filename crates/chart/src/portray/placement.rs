//! Where on a feature a symbol goes, and how its parts lie there.

use super::canvas::At;
use super::instructions::Symbol;

/// A place for a symbol: a position in pixels, and the direction of the line there in degrees
/// clockwise from up, when it is on a line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Anchor {
    pub at: At,
    pub heading: f64,
}

/// The place on a line at `part` of its length, from 0 to 1.
pub(super) fn along(line: &[At], part: f64) -> Option<Anchor> {
    let length = |pair: &[At]| match pair {
        [a, b] => (b.0 - a.0).hypot(b.1 - a.1),
        _ => 0.0,
    };
    let mut left = line.windows(2).map(length).sum::<f64>() * part;
    let mut found = None;
    for pair in line.windows(2) {
        let [a, b] = *pair else {
            continue;
        };
        let here = length(pair);
        if here > 0.0 {
            let share = (left / here).clamp(0.0, 1.0);
            found = Some(Anchor {
                at: (a.0 + (b.0 - a.0) * share, a.1 + (b.1 - a.1) * share),
                heading: (b.0 - a.0).atan2(a.1 - b.1).to_degrees(),
            });
            if left <= here {
                break;
            }
            left -= here;
        }
    }
    found
}

/// A ring cut to the box from the corner of the picture to `size` (S-100 Part 9a,
/// `AreaPlacement:VisibleParts`): what is left is inside the same rings as before.
pub(super) fn visible(ring: &[At], size: (f64, f64)) -> Vec<At> {
    let mut ring = ring.to_vec();
    // One side of the box after another, each as how far inside a point is.
    for side in 0..4 {
        let depth = |at: At| match side {
            0 => at.0,
            1 => size.0 - at.0,
            2 => at.1,
            _ => size.1 - at.1,
        };
        let mut kept = Vec::with_capacity(ring.len());
        for (&from, &to) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let (a, b) = (depth(from), depth(to));
            if a >= 0.0 {
                kept.push(from);
            }
            if (a >= 0.0) != (b >= 0.0) {
                let share = a / (a - b);
                kept.push((
                    from.0 + (to.0 - from.0) * share,
                    from.1 + (to.1 - from.1) * share,
                ));
            }
        }
        ring = kept;
    }
    ring
}

/// A position inside the rings of an area: the middle of the widest stretch of the row half way
/// down them.
pub(super) fn inside(rings: &[Vec<At>]) -> Option<At> {
    let rows = rings
        .iter()
        .flatten()
        .fold((f64::MAX, f64::MIN), |r, at| (r.0.min(at.1), r.1.max(at.1)));
    let middle = f64::midpoint(rows.0, rows.1);
    let mut crossings: Vec<f64> = rings
        .iter()
        .flat_map(|ring| ring.iter().zip(ring.iter().cycle().skip(1)))
        .filter(|(a, b)| (a.1 > middle) != (b.1 > middle))
        .map(|(a, b)| a.0 + (middle - a.1) / (b.1 - a.1) * (b.0 - a.0))
        .collect();
    crossings.sort_by(f64::total_cmp);
    crossings
        .as_chunks::<2>()
        .0
        .iter()
        .max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0])))
        .map(|&[from, to]| (f64::midpoint(from, to), middle))
}

/// How the millimetres of a symbol become pixels at an anchor: scaled, turned, then moved by the
/// offset, which is to the right and up.
pub(super) fn placed(
    symbol: &Symbol,
    anchor: Anchor,
    pixels_a_millimetre: f64,
) -> impl Fn((f64, f64)) -> At + use<> {
    let turn = symbol.rotation + if symbol.along { anchor.heading } else { 0.0 };
    let (sine, cosine) = turn.to_radians().sin_cos();
    let size = pixels_a_millimetre * symbol.scale;
    let (right, up) = symbol.offset;
    let from = (
        anchor.at.0 + right * pixels_a_millimetre,
        anchor.at.1 - up * pixels_a_millimetre,
    );
    // With y down, this turns clockwise on the screen.
    move |(x, y)| {
        (
            from.0 + (x * cosine - y * sine) * size,
            from.1 + (x * sine + y * cosine) * size,
        )
    }
}

#[cfg(test)]
mod tests;
