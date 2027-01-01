//! Which cell is seen at the scale of a picture, and where it is enlarged (SPEC-0299).

use super::Sheet;
use super::picture::Frame;
use crate::model::{Class, Value};
use crate::pieces::Shape;
use crate::query::Stored;

/// A cell suits a picture whose scale denominator is at most this many times its own.
const MOST_REDUCED: f64 = 4.0;
/// And at least its own divided by this: from here on it is grossly enlarged.
const GROSSLY: f64 = 2.0;

/// The scales that charts are made for (S-101), by their denominators, from the smallest scale.
const STEPS: [u32; 15] = [
    10_000_000, 3_500_000, 1_500_000, 700_000, 350_000, 180_000, 90_000, 45_000, 22_000, 12_000,
    8_000, 4_000, 3_000, 2_000, 1_000,
];
/// A jump of more steps than this is bounded by a line (S-98 C-12.1.4).
const GREAT_JUMP: usize = 3;

/// Where a cell lies among the others: the higher, the nearer the top.
fn rank(scale: Option<u32>, display: f64) -> (u8, f64) {
    let Some(scale) = scale.map(f64::from).filter(|&scale| scale > 0.0) else {
        return (0, 0.0);
    };
    if display <= scale * MOST_REDUCED && display * GROSSLY >= scale {
        // The more detailed of those that suit.
        (2, -scale)
    } else {
        // The nearest by ratio of those that do not.
        (1, -(scale / display).ln().abs())
    }
}

/// Puts the sheets in the order in which they are drawn; equals keep the order they had.
pub(super) fn order(sheets: &mut [Sheet<'_>], display: f64) {
    sheets.sort_by(|a, b| {
        let (a, b) = (rank(a.scale, display), rank(b.scale, display));
        a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
    });
}

/// The features that say what a cell covers.
pub(super) fn coverage<'a, 'b>(features: &'b [Stored<'a>]) -> impl Iterator<Item = &'b Stored<'a>> {
    features.iter().filter(|feature| {
        feature.class == Class::Coverage
            && feature.record.values.coverage_category == Value::Given(1)
    })
}

/// The rings of the areas a cell covers, in pixels.
fn areas<'a>(
    frame: &'a Frame,
    features: &'a [Stored<'a>],
) -> impl Iterator<Item = Vec<Vec<(f64, f64)>>> + 'a {
    coverage(features)
        .flat_map(|feature| feature.pieces)
        .filter_map(|piece| match &piece.shape {
            Shape::Area(rings) => Some(
                rings
                    .iter()
                    .map(|ring| ring.iter().map(|&at| frame.pixel(at)).collect())
                    .collect(),
            ),
            _ => None,
        })
}

/// The scale denominator of the most detailed cell that covers something of the picture; a
/// box about each area is near enough.
pub(super) fn finest_in(frame: &Frame, sheets: &[Sheet<'_>]) -> Option<u32> {
    let shown = |rings: Vec<Vec<(f64, f64)>>| {
        let (low, high) = box_of(&rings);
        low.0 < f64::from(frame.width)
            && low.1 < f64::from(frame.height)
            && high.0 > 0.0
            && high.1 > 0.0
    };
    sheets
        .iter()
        .filter(|sheet| areas(frame, sheet.features).any(shown))
        .filter_map(|sheet| sheet.scale)
        .min()
}

/// Whether a cell is one that fills in beside finer ones, grossly enlarged.
pub(super) fn fills_in(scale: Option<u32>, finest: Option<u32>, display: f64) -> bool {
    match (scale, finest) {
        (Some(scale), Some(finest)) => scale > finest && f64::from(scale) >= display * GROSSLY,
        _ => false,
    }
}

/// Whether a cell lies on one whose data is of a very different, coarser scale: the two
/// coverages meet, by their boxes, and more than [`GREAT_JUMP`] steps are between them.
pub(super) fn great_jump(frame: &Frame, under: &Sheet<'_>, over: &Sheet<'_>) -> bool {
    let (Some(under_scale), Some(over_scale)) = (under.scale, over.scale) else {
        return false;
    };
    let step = |scale: u32| STEPS.iter().filter(|&&step| step > scale).count();
    if step(over_scale).saturating_sub(step(under_scale)) <= GREAT_JUMP {
        return false;
    }
    let boxes: Vec<_> = areas(frame, under.features).map(|r| box_of(&r)).collect();
    areas(frame, over.features)
        .map(|r| box_of(&r))
        .any(|(low, high)| {
            boxes.iter().any(|&(other_low, other_high)| {
                low.0 < other_high.0
                    && other_low.0 < high.0
                    && low.1 < other_high.1
                    && other_low.1 < high.1
            })
        })
}

/// The corners of the box about rings.
fn box_of(rings: &[Vec<(f64, f64)>]) -> ((f64, f64), (f64, f64)) {
    let (mut low, mut high) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
    for &(x, y) in rings.iter().flatten() {
        low = (low.0.min(x), low.1.min(y));
        high = (high.0.max(x), high.1.max(y));
    }
    (low, high)
}

/// Whether a point is inside an odd number of the rings.
fn inside(rings: &[Vec<(f64, f64)>], (x, y): (f64, f64)) -> bool {
    let mut odd = false;
    for ring in rings {
        let next = ring.iter().cycle().skip(1);
        for (&(ax, ay), &(bx, by)) in ring.iter().zip(next) {
            if (ay > y) != (by > y) && x < ax + (y - ay) / (by - ay) * (bx - ax) {
                odd = !odd;
            }
        }
    }
    odd
}

/// How many times the cell seen at the middle of the picture is enlarged beyond its scale; the
/// sheets in the order in which they are drawn.
pub(super) fn enlarged(frame: &Frame, sheets: &[Sheet<'_>]) -> Option<f64> {
    let middle = (f64::from(frame.width) / 2.0, f64::from(frame.height) / 2.0);
    let seen = sheets
        .iter()
        .rev()
        .find(|sheet| areas(frame, sheet.features).any(|rings| inside(&rings, middle)))?;
    let factor = f64::from(seen.scale?) / frame.denominator();
    (factor > 1.0).then_some(factor)
}

#[cfg(test)]
mod tests;
