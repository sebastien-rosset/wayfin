//! Legs between two positions: cross-track, along-track and distance to the segment.
//!
//! Accuracy (SPEC-0004): within 1 mm of the intercept method on GeographicLib for legs up to
//! 1,000 km and positions up to 100 km from them.

use crate::{Angle, Distance, Position, geodesic, rhumb_line};

/// The path a leg follows between its end points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegKind {
    /// The shortest geodesic.
    Geodesic,
    /// The rhumb line (constant course).
    RhumbLine,
}

/// A directed leg from `start` to `end`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Leg {
    start: Position,
    end: Position,
    kind: LegKind,
}

/// Where a position is relative to a leg: both signed distances of [`Leg::offsets`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Offsets {
    /// As [`Leg::cross_track`].
    pub cross_track: Distance,
    /// As [`Leg::along_track`].
    pub along_track: Distance,
}

/// Distance from a position to a leg segment, and the closest point of the segment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SegmentDistance {
    /// Geodesic distance to the closest point, in metres (never negative).
    pub distance: Distance,
    /// Closest point of the segment, end points included.
    pub closest: Position,
}

impl Leg {
    /// A leg of the given kind.
    pub fn new(kind: LegKind, start: Position, end: Position) -> Self {
        Leg { start, end, kind }
    }

    /// A geodesic leg.
    pub fn geodesic(start: Position, end: Position) -> Self {
        Self::new(LegKind::Geodesic, start, end)
    }

    /// A rhumb line leg.
    pub fn rhumb_line(start: Position, end: Position) -> Self {
        Self::new(LegKind::RhumbLine, start, end)
    }

    /// Start of the leg.
    pub fn start(&self) -> Position {
        self.start
    }

    /// End of the leg.
    pub fn end(&self) -> Position {
        self.end
    }

    /// Kind of path the leg follows.
    pub fn kind(&self) -> LegKind {
        self.kind
    }

    /// Length of the leg along its path.
    pub fn length(&self) -> Distance {
        self.track().length
    }

    /// Signed cross-track distance of `p`: the length of the geodesic from `p` that meets the
    /// (extended) leg at a right angle; positive when `p` is to starboard of the direction of
    /// travel. For a zero-length leg, the distance from the start to `p` (never negative).
    pub fn cross_track(&self, p: Position) -> Distance {
        self.offsets(p).cross_track
    }

    /// Signed along-track distance of `p`: from the start to the foot of the perpendicular,
    /// along the leg; negative before the start. Zero for a zero-length leg.
    pub fn along_track(&self, p: Position) -> Distance {
        self.offsets(p).along_track
    }

    /// Cross-track and along-track distance of `p`, for the cost of one of them: the foot of the
    /// perpendicular is found once.
    pub fn offsets(&self, p: Position) -> Offsets {
        match self.foot(p) {
            Some(foot) => Offsets {
                cross_track: Distance::from_metres(foot.cross_track),
                along_track: Distance::from_metres(foot.along_track),
            },
            None => Offsets {
                cross_track: geodesic::inverse(self.start, p).distance,
                along_track: Distance::ZERO,
            },
        }
    }

    /// Distance from `p` to the segment and its closest point: the foot of the perpendicular when
    /// it falls on the segment, otherwise the nearer end point.
    pub fn distance_to(&self, p: Position) -> SegmentDistance {
        let to_start = geodesic::inverse(self.start, p).distance;
        let Some(foot) = self.foot(p) else {
            return SegmentDistance {
                distance: to_start,
                closest: self.start,
            };
        };
        let length = self.track().length.metres();
        if foot.along_track >= 0.0 && foot.along_track <= length {
            return SegmentDistance {
                distance: Distance::from_metres(foot.cross_track.abs()),
                closest: foot.position,
            };
        }
        let to_end = geodesic::inverse(self.end, p).distance;
        if to_start.metres() <= to_end.metres() {
            SegmentDistance {
                distance: to_start,
                closest: self.start,
            }
        } else {
            SegmentDistance {
                distance: to_end,
                closest: self.end,
            }
        }
    }

    /// The point of the leg at `distance` from its start and the direction of travel there, or
    /// `None` for a leg of no length.
    pub(crate) fn place(&self, distance: Distance) -> Option<(Position, Angle)> {
        let track = self.track();
        if track.length == Distance::ZERO {
            return None;
        }
        self.point_at(&track, self.limits(&track), distance.metres())
            .map(|(position, course)| (position, Angle::from_radians(course)))
    }

    /// Initial azimuth or course and length of the leg's path.
    fn track(&self) -> Track {
        if self.start.coincides_with(&self.end) {
            return Track {
                azimuth: 0.0,
                length: Distance::ZERO,
            };
        }
        match self.kind {
            LegKind::Geodesic => {
                let r = geodesic::inverse(self.start, self.end);
                Track {
                    azimuth: r.initial_azimuth.radians(),
                    length: r.distance,
                }
            }
            LegKind::RhumbLine => {
                let r = rhumb_line::inverse(self.start, self.end);
                Track {
                    azimuth: r.course.radians(),
                    length: r.distance,
                }
            }
        }
    }

    /// The range of along-track distances the extended leg covers: unbounded for a geodesic, and
    /// from pole to pole for a rhumb line, which is not defined beyond a pole.
    fn limits(&self, track: &Track) -> (f64, f64) {
        match self.kind {
            LegKind::Geodesic => (f64::NEG_INFINITY, f64::INFINITY),
            LegKind::RhumbLine => {
                rhumb_line::path_limits(self.start, Angle::from_radians(track.azimuth))
            }
        }
    }

    /// The point `s` metres along the extended leg (held within `limits`) and the direction of
    /// travel there.
    fn point_at(&self, track: &Track, limits: (f64, f64), s: f64) -> Option<(Position, f64)> {
        let distance = Distance::from_metres(s.clamp(limits.0, limits.1));
        let azimuth = Angle::from_radians(track.azimuth);
        match self.kind {
            LegKind::Geodesic => geodesic::direct(self.start, azimuth, distance)
                .ok()
                .map(|r| (r.end, r.final_azimuth.radians())),
            LegKind::RhumbLine => rhumb_line::direct(self.start, azimuth, distance)
                .ok()
                .map(|end| (end, track.azimuth)),
        }
    }

    /// Foot of the perpendicular from `p` to the extended leg. `None` only for a zero-length leg.
    ///
    /// The intercept iteration on the along-track distance finds it in a few steps. Where it
    /// does not converge, and for rhumb lines reaching above 75° latitude (which spiral tightly
    /// round the pole), the foot is instead the point of the leg's path closest to `p`, searched
    /// within one leg length either side of the leg and never beyond a pole. A rhumb line that
    /// ends at a pole therefore has the pole as its foot for a point beyond it.
    fn foot(&self, p: Position) -> Option<Foot> {
        let track = self.track();
        if track.length == Distance::ZERO {
            return None;
        }
        let limits = self.limits(&track);
        let high_latitude_rhumb = self.kind == LegKind::RhumbLine
            && self
                .start
                .latitude_degrees()
                .abs()
                .max(self.end.latitude_degrees().abs())
                > SPIRAL_LATITUDE_DEG;
        let found = if high_latitude_rhumb {
            None
        } else {
            self.foot_by_iteration(&track, limits, p, None)
        };
        let (s, at) = match found {
            Some(found) => found,
            None => {
                // A search finds the closest point only to about a centimetre, since the
                // distance is flat there; the iteration then polishes it, if it agrees.
                let searched = self.foot_by_search(&track, limits, p)?;
                match self.foot_by_iteration(&track, limits, p, Some(searched.0)) {
                    Some(polished)
                        if distance_between(polished.1.0, p)
                            <= distance_between(searched.1.0, p) + POLISH_MARGIN_M =>
                    {
                        polished
                    }
                    _ => searched,
                }
            }
        };
        let to_p = geodesic::inverse(at.0, p);
        let side = (to_p.initial_azimuth.radians() - at.1).sin();
        let distance = to_p.distance.metres();
        Some(Foot {
            along_track: s,
            cross_track: if side < 0.0 { -distance } else { distance },
            position: at.0,
        })
    }

    /// The intercept iteration; `None` if it does not converge.
    fn foot_by_iteration(
        &self,
        track: &Track,
        limits: (f64, f64),
        p: Position,
        from: Option<f64>,
    ) -> Option<(f64, (Position, f64))> {
        // First estimate, unless given: right spherical triangle from the start.
        let first = geodesic::inverse(self.start, p);
        let mut s = from
            .unwrap_or_else(|| {
                spherical_along(
                    MEAN_RADIUS_M,
                    first.distance.metres(),
                    first.initial_azimuth.radians() - track.azimuth,
                )
            })
            .clamp(limits.0, limits.1);
        let mut at = self.point_at(track, limits, s)?;
        for _ in 0..MAX_ITERATIONS {
            let to_p = geodesic::inverse(at.0, p);
            let step = if to_p.distance == Distance::ZERO {
                0.0
            } else {
                spherical_along(
                    gaussian_radius(at.0.latitude_radians()),
                    to_p.distance.metres(),
                    to_p.initial_azimuth.radians() - at.1,
                )
            };
            let next = (s + step).clamp(limits.0, limits.1);
            let moved = (next - s).abs();
            s = next;
            at = self.point_at(track, limits, s)?;
            if moved < CONVERGED_M {
                return Some((s, at));
            }
        }
        None
    }

    /// The point of the leg's path closest to `p`: a coarse scan, then golden-section search in
    /// the best cell.
    fn foot_by_search(
        &self,
        track: &Track,
        limits: (f64, f64),
        p: Position,
    ) -> Option<(f64, (Position, f64))> {
        let reach = track.length.metres().max(1.0);
        let lo = limits.0.max(-reach);
        let hi = limits.1.min(track.length.metres() + reach);
        let distance_at = |s: f64| {
            self.point_at(track, limits, s)
                .map(|at| geodesic::inverse(at.0, p).distance.metres())
                .unwrap_or(f64::INFINITY)
        };
        let step = (hi - lo) / SCAN_CELLS as f64;
        let mut best = 0;
        let mut best_distance = f64::INFINITY;
        for i in 0..=SCAN_CELLS {
            let d = distance_at(lo + step * i as f64);
            if d < best_distance {
                best_distance = d;
                best = i;
            }
        }
        let mut a = lo + step * best.saturating_sub(1) as f64;
        let mut b = (lo + step * (best + 1) as f64).min(hi);
        let ratio = (5.0_f64.sqrt() - 1.0) / 2.0;
        for _ in 0..GOLDEN_STEPS {
            let (c, d) = (b - ratio * (b - a), a + ratio * (b - a));
            if distance_at(c) < distance_at(d) {
                b = d;
            } else {
                a = c;
            }
        }
        // The scan's own best point wins if the refinement did not improve on it.
        let s = (a + b) / 2.0;
        let s = if distance_at(s) <= best_distance {
            s
        } else {
            lo + step * best as f64
        };
        self.point_at(track, limits, s).map(|at| (s, at))
    }
}

/// A polished foot is accepted if it is no more than this farther from `p` than the searched one.
const POLISH_MARGIN_M: f64 = 1e-6;

fn distance_between(a: Position, b: Position) -> f64 {
    geodesic::inverse(a, b).distance.metres()
}

/// Mean Earth radius, used only for first estimates.
const MEAN_RADIUS_M: f64 = 6_371_008.8;
const MAX_ITERATIONS: usize = 40;
/// The along-track iteration stops when a step is shorter than this. A position is resolved to
/// about 1e-9 m, so a smaller tolerance would rarely be met; the steps shrink quadratically, so
/// the last one taken is far below the 1 mm target.
const CONVERGED_M: f64 = 1e-6;
/// Rhumb lines with an end above this latitude are searched, not iterated (see `Leg::foot`).
const SPIRAL_LATITUDE_DEG: f64 = 75.0;
/// Cells of the coarse scan, and golden-section steps, of the search.
const SCAN_CELLS: usize = 64;
const GOLDEN_STEPS: usize = 60;

struct Track {
    azimuth: f64,
    length: Distance,
}

struct Foot {
    along_track: f64,
    cross_track: f64,
    position: Position,
}

/// Distance along a track to the foot of the perpendicular from a point `distance` away at an
/// angle `offset` from the track, on a sphere of the given radius.
fn spherical_along(radius: f64, distance: f64, offset: f64) -> f64 {
    let angle = distance / radius;
    radius * (angle.sin() * offset.cos()).atan2(angle.cos())
}

/// Gaussian radius of curvature, sqrt(M N), at a latitude in radians.
fn gaussian_radius(latitude: f64) -> f64 {
    const A: f64 = 6_378_137.0;
    const E2: f64 = 0.006_694_379_990_141_316;
    let s = latitude.sin();
    let w = 1.0 - E2 * s * s;
    A * (1.0 - E2).sqrt() / w
}

#[cfg(test)]
mod tests;
