//! Rhumb lines (loxodromes) on WGS84: legs of constant course.
//!
//! Accuracy (SPEC-0004): distance within 1 mm and course within 1e-9 rad of GeographicLib.

use core::f64::consts::{FRAC_PI_2, PI};

use crate::{Angle, DirectError, Distance, Position};

// WGS84.
const A: f64 = 6_378_137.0;
const F: f64 = 1.0 / 298.257_223_563;
const E2: f64 = F * (2.0 - F);

/// Ending within this distance of a pole counts as ending at it, absorbing rounding.
const POLE_SNAP_M: f64 = 1e-6;
/// Longest piece of meridian integrated in one Gauss-Legendre step, in radians.
const ARC_PIECE_RAD: f64 = 0.3;

/// Latitude difference (radians) below which an inverse problem uses the mid-latitude form.
const NEAR_PARALLEL_RAD: f64 = 1e-200;

// Five-point Gauss-Legendre nodes and weights on [-1, 1].
const GL_NODES: [f64; 2] = [0.538_469_310_105_683_1, 0.906_179_845_938_664];
const GL_WEIGHTS: [f64; 3] = [
    0.568_888_888_888_888_9,
    0.478_628_670_499_366_5,
    0.236_926_885_056_189_1,
];

/// Solution of the rhumb line inverse problem.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RhumbLineInverse {
    /// Length of the rhumb line, in metres.
    pub distance: Distance,
    /// Constant course, clockwise from true north.
    pub course: Angle,
}

/// First eccentricity of the WGS84 ellipsoid.
fn eccentricity() -> f64 {
    E2.sqrt()
}

/// Meridian radius of curvature at latitude `phi` (radians), in metres.
fn meridian_radius(phi: f64) -> f64 {
    let s = phi.sin();
    A * (1.0 - E2) / (1.0 - E2 * s * s).powf(1.5)
}

/// Prime-vertical radius of curvature at latitude `phi` (radians), in metres.
fn prime_vertical_radius(phi: f64) -> f64 {
    let s = phi.sin();
    A / (1.0 - E2 * s * s).sqrt()
}

/// Length along a meridian from latitude `phi1` to `phi1 + h` (radians), signed like `h`.
///
/// Integrates the meridian radius of curvature with composite Gauss-Legendre steps; the
/// integrand varies by under 1% from equator to pole, so this is accurate to well under a
/// nanometre, and it is relatively accurate for small `h`.
fn meridian_arc(phi1: f64, h: f64) -> f64 {
    let pieces = (h.abs() / ARC_PIECE_RAD).ceil().max(1.0);
    let step = h / pieces;
    let mut total = 0.0;
    let mut start = phi1;
    let mut i = 0.0;
    while i < pieces {
        let mid = start + step / 2.0;
        let half = step / 2.0;
        let mut sum = GL_WEIGHTS[0] * meridian_radius(mid);
        sum += GL_WEIGHTS[1]
            * (meridian_radius(mid + GL_NODES[0] * half)
                + meridian_radius(mid - GL_NODES[0] * half));
        sum += GL_WEIGHTS[2]
            * (meridian_radius(mid + GL_NODES[1] * half)
                + meridian_radius(mid - GL_NODES[1] * half));
        total += sum * half;
        start += step;
        i += 1.0;
    }
    total
}

/// 1 - sin(latitude), for a latitude in degrees, without cancellation near the north pole.
fn one_minus_sin(lat_deg: f64) -> f64 {
    2.0 * ((90.0 - lat_deg) / 2.0).to_radians().sin().powi(2)
}

/// 1 + sin(latitude), for a latitude in degrees, without cancellation near the south pole.
fn one_plus_sin(lat_deg: f64) -> f64 {
    2.0 * ((90.0 + lat_deg) / 2.0).to_radians().sin().powi(2)
}

/// Difference of isometric latitudes between latitudes `lat1` and `lat2` (degrees, strictly
/// between the poles), with `h` their difference in radians.
///
/// The isometric latitude is ln((1 + sin φ) / (1 - sin φ)) / 2 - e atanh(e sin φ). The first
/// term's difference is written with the factors 1 ± sin φ taken from the colatitude, so it stays
/// accurate when `h` is tiny and when an end point is metres from a pole. `h` is passed in
/// because it is known more accurately than the difference of two latitudes.
fn isometric_difference(lat1: f64, lat2: f64, h: f64) -> f64 {
    let e = eccentricity();
    let (s1, s2) = (lat1.to_radians().sin(), lat2.to_radians().sin());
    // sin(lat2) - sin(lat1) = 2 cos(mean latitude) sin(h / 2). Within one hemisphere the mean
    // latitude's cosine is taken from the colatitude from the nearer pole, which is exact in
    // degrees even a few nanometres from the pole.
    let cos_mean = if lat1 * lat2 > 0.0 {
        ((90.0 - lat1.abs() + 90.0 - lat2.abs()) / 2.0)
            .to_radians()
            .sin()
    } else {
        ((lat1 + lat2) / 2.0).to_radians().cos()
    };
    let ds = 2.0 * cos_mean * (h / 2.0).sin();
    let (minus1, plus1) = (one_minus_sin(lat1), one_plus_sin(lat1));
    let (minus2, plus2) = (one_minus_sin(lat2), one_plus_sin(lat2));
    // ratio - 1 is small when `h` is: use log1p there and the ratio itself otherwise.
    let ratio_less_one = 2.0 * ds / (minus2 * plus1);
    let log_ratio = if ratio_less_one.abs() < 0.5 {
        ratio_less_one.ln_1p()
    } else {
        (plus2 * minus1 / (minus2 * plus1)).ln()
    };
    0.5 * log_ratio - e * (e * ds / (1.0 - E2 * s1 * s2)).atanh()
}

/// Longitude difference from `a` to `b` in degrees, in (-180, 180].
fn longitude_difference(a: f64, b: f64) -> f64 {
    let mut d = (b - a) % 360.0;
    if d > 180.0 {
        d -= 360.0;
    } else if d <= -180.0 {
        d += 360.0;
    }
    d
}

/// Range of distances along the rhumb line from `start` on `course` that lie between the poles,
/// as (negative limit, positive limit); infinite for a line along a parallel.
pub(crate) fn path_limits(start: Position, course: Angle) -> (f64, f64) {
    let cos_a = course.radians().cos();
    let (phi1, lat1) = (start.latitude_radians(), start.latitude_degrees());
    let north = meridian_arc(phi1, (90.0 - lat1).to_radians()).abs();
    let south = meridian_arc(phi1, (-90.0 - lat1).to_radians()).abs();
    if cos_a > 0.0 {
        (-south / cos_a, north / cos_a)
    } else if cos_a < 0.0 {
        (north / cos_a, -south / cos_a)
    } else {
        (f64::NEG_INFINITY, f64::INFINITY)
    }
}

/// Shortest rhumb line from `a` to `b` (longitude difference at most 180°).
///
/// Coincident positions have a distance of exactly 0 and, by convention, course 0 (true north).
/// A rhumb line to or from a pole runs along a meridian.
pub fn inverse(a: Position, b: Position) -> RhumbLineInverse {
    if a.coincides_with(&b) {
        return RhumbLineInverse {
            distance: Distance::ZERO,
            course: Angle::ZERO,
        };
    }
    let (lat1, lat2) = (a.latitude_degrees(), b.latitude_degrees());
    let phi1 = a.latitude_radians();
    let h = (lat2 - lat1).to_radians();
    let dlon = longitude_difference(a.longitude_degrees(), b.longitude_degrees()).to_radians();

    // Along a meridian (also the only way to or from a pole).
    if lat1.abs() == 90.0 || lat2.abs() == 90.0 || dlon == 0.0 {
        return RhumbLineInverse {
            distance: Distance::from_metres(meridian_arc(phi1, h).abs()),
            course: Angle::from_radians(if h > 0.0 { 0.0 } else { PI }),
        };
    }
    // Along a parallel.
    if h == 0.0 {
        return RhumbLineInverse {
            distance: Distance::from_metres(dlon.abs() * prime_vertical_radius(phi1) * phi1.cos()),
            course: Angle::from_radians(FRAC_PI_2.copysign(dlon)),
        };
    }
    // A latitude difference this small only happens next to the equator (elsewhere two distinct
    // latitudes differ by far more). The ratio of the two vanishing differences below is 0/0 or
    // badly rounded there, so use the mid-latitude form: the isometric-latitude difference is
    // `h * M / (N cos phi)` to within a relative error of order h², and so
    // `distance = hypot(M h, N cos(phi) dlon)` and `course = atan2(N cos(phi) dlon, M h)`.
    if h.abs() < NEAR_PARALLEL_RAD {
        let phi_m = phi1 + 0.5 * h;
        let across = meridian_radius(phi_m) * h;
        let along = prime_vertical_radius(phi_m) * phi_m.cos() * dlon;
        return RhumbLineInverse {
            distance: Distance::from_metres(across.hypot(along)),
            course: Angle::from_radians(along.atan2(across)),
        };
    }
    let dpsi = isometric_difference(lat1, lat2, h);
    let course = dlon.atan2(dpsi);
    let distance = meridian_arc(phi1, h).abs() * dlon.hypot(dpsi) / dpsi.abs();
    RhumbLineInverse {
        distance: Distance::from_metres(distance),
        course: Angle::from_radians(course),
    }
}

/// End of the rhumb line leaving `start` on `course` after `distance`.
///
/// Returns [`DirectError::NotFinite`] for a NaN or infinite course or distance and
/// [`DirectError::BeyondPole`] when the line would pass beyond a pole. A line ending exactly
/// at a pole returns the pole. From a pole the line leaves along the meridian of the start
/// position, so only the north or south component of the course counts.
pub fn direct(start: Position, course: Angle, distance: Distance) -> Result<Position, DirectError> {
    let (alpha, s) = (course.radians(), distance.metres());
    if !alpha.is_finite() || !s.is_finite() {
        return Err(DirectError::NotFinite);
    }
    if s == 0.0 {
        return Ok(start);
    }
    let (sin_a, cos_a) = alpha.sin_cos();
    let phi1 = start.latitude_radians();
    let lat1 = start.latitude_degrees();
    let lon1 = start.longitude_degrees();
    let delta_m = s * cos_a;
    let build =
        |lat: f64, lon: f64| Position::from_degrees(lat, lon).map_err(|_| DirectError::NotFinite);

    // Length of meridian from the start to the pole it is heading for.
    let to_pole = if delta_m >= 0.0 {
        90.0 - lat1
    } else {
        -90.0 - lat1
    };
    let pole_arc = meridian_arc(phi1, to_pole.to_radians()).abs();
    if delta_m.abs() > pole_arc + POLE_SNAP_M {
        return Err(DirectError::BeyondPole);
    }
    let pole_lat = 90.0_f64.copysign(delta_m);
    if delta_m.abs() >= pole_arc - POLE_SNAP_M {
        return build(pole_lat, lon1);
    }

    // Latitude change h (radians) with meridian_arc(phi1, h) == delta_m, by Newton's method.
    let mut h = delta_m / meridian_radius(phi1);
    for _ in 0..8 {
        let residual = meridian_arc(phi1, h) - delta_m;
        let step = residual / meridian_radius(phi1 + h);
        h -= step;
        if step.abs() <= 1e-17 + h.abs() * 1e-16 {
            break;
        }
    }
    let lat2 = lat1 + h.to_degrees();
    if lat1.abs() == 90.0 {
        return build(lat2, lon1);
    }
    let dlon = if h == 0.0 {
        // Due east or west: along the parallel.
        s * sin_a / (prime_vertical_radius(phi1) * phi1.cos())
    } else {
        (sin_a / cos_a) * isometric_difference(lat1, lat2, h)
    };
    build(lat2, lon1 + dlon.to_degrees())
}

#[cfg(test)]
mod tests;
