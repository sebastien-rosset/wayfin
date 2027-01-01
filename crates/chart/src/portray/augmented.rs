//! Lines that are not part of the chart, drawn about the point of a feature: the legs and arcs
//! of lights (SPEC-0279).

use super::canvas::At;
use super::picture::{Frame, PIXELS_A_MILLIMETRE};
use crate::pieces::Point;

/// The most arcs of one path.
pub(super) const MAX_ARCS: usize = 64;

/// The largest size on the picture, in millimetres: far past the edge of the widest one.
const MAX_MILLIMETRES: f64 = 10_000.0;

/// The longest length on the ground, in metres: 1000 nautical miles.
const MAX_METRES: f64 = 1_852_000.0;

/// How long a ray is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Length {
    /// On the picture.
    Millimetres(f64),
    /// On the ground.
    Metres(f64),
}

/// A line about a point. Bearings are in degrees clockwise from north.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Augmented {
    /// From the point.
    Ray {
        /// Where it goes.
        bearing: f64,
        /// How far.
        length: Length,
    },
    /// About the point.
    Arc {
        /// The centre, right of the point and above it, in millimetres.
        centre: (f64, f64),
        /// The radius, in millimetres.
        radius: f64,
        /// The bearing it starts at.
        start: f64,
        /// How far round it goes, clockwise when positive.
        sweep: f64,
    },
}

fn number(text: Option<&str>) -> Option<f64> {
    text?.parse().ok().filter(|number: &f64| number.is_finite())
}

/// A size from nothing to the largest.
fn size(text: Option<&str>, largest: f64) -> Option<f64> {
    number(text).filter(|size| (0.0..=largest).contains(size))
}

/// Reads what follows `AugmentedRay:`, the direction and the length, each after its units.
pub(super) fn ray(text: &str) -> Option<Augmented> {
    let mut parts = text.split(',');
    // North is up, so a bearing is the same on the picture and on the ground.
    parts
        .next()
        .filter(|crs| matches!(*crs, "GeographicCRS" | "LocalCRS"))?;
    let bearing = number(parts.next())?;
    let length = match parts.next()? {
        "LocalCRS" => Length::Millimetres(size(parts.next(), MAX_MILLIMETRES)?),
        "GeographicCRS" => Length::Metres(size(parts.next(), MAX_METRES)?),
        _ => return None,
    };
    Some(Augmented::Ray { bearing, length })
}

/// Reads what follows `ArcByRadius:`: the centre, the radius, the start and the sweep.
pub(super) fn arc(text: &str) -> Option<Augmented> {
    let mut parts = text.split(',');
    let mut next = || number(parts.next());
    let centre = (next()?, next()?);
    let radius = next().filter(|radius| (0.0..=MAX_MILLIMETRES).contains(radius))?;
    let (start, sweep) = (next()?, next()?);
    Some(Augmented::Arc {
        centre,
        radius,
        start,
        sweep: sweep.clamp(-360.0, 360.0),
    })
}

/// Whether what follows `AugmentedPath:` can be drawn: the units of positions, angles and
/// distances, with distances on the picture.
pub(super) fn path(text: &str) -> bool {
    let mut parts = text.split(',');
    let mut next = || parts.next().unwrap_or_default();
    let (position, angle, distance) = (next(), next(), next());
    let known = |crs| matches!(crs, "GeographicCRS" | "LocalCRS");
    position == "LocalCRS" && known(angle) && distance == "LocalCRS"
}

impl Augmented {
    /// The pixels it runs through about the point of a feature.
    pub(super) fn line(&self, frame: &Frame, at: Point) -> Vec<At> {
        let (x, y) = frame.pixel(at);
        let out = |from: At, bearing: f64, pixels: f64| {
            let (sin, cos) = bearing.to_radians().sin_cos();
            (from.0 + pixels * sin, from.1 - pixels * cos)
        };
        match *self {
            Self::Ray { bearing, length } => {
                let pixels = match length {
                    Length::Millimetres(long) => long * PIXELS_A_MILLIMETRE,
                    Length::Metres(long) => long * frame.pixels_a_metre(at.degrees().1),
                };
                vec![(x, y), out((x, y), bearing, pixels)]
            }
            Self::Arc {
                centre,
                radius,
                start,
                sweep,
            } => {
                let centre = (
                    x + centre.0 * PIXELS_A_MILLIMETRE,
                    y - centre.1 * PIXELS_A_MILLIMETRE,
                );
                // A piece for every 3 degrees.
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let pieces = (sweep.abs() / 3.0).ceil().max(1.0) as u32;
                (0..=pieces)
                    .map(|piece| {
                        let bearing = start + sweep * f64::from(piece) / f64::from(pieces);
                        out(centre, bearing, radius * PIXELS_A_MILLIMETRE)
                    })
                    .collect()
            }
        }
    }
}
