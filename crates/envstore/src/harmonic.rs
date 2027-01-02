//! Tide heights and streams from harmonic constants (SPEC-0255): the constituents, astronomical
//! arguments and nodal corrections of Schureman, *Manual of harmonic analysis and prediction of
//! tides* (1958), with the mean longitudes of Meeus, *Astronomical algorithms*.

mod events;
mod subordinate;

pub use events::{Event, Kind, LONGEST_SPAN};
pub use subordinate::{Offsets, Shift};

/// Angles that move with the sun and the moon, in turns of the argument of a constituent: the hour
/// angle of the mean sun, the mean longitudes of the moon, the sun, the lunar perigee and the solar
/// perigee, and a fixed angle in quarter turns.
type Argument = [i8; 6];

/// The nodal corrections of one kind.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Base {
    M2,
    O1,
    K1,
    K2,
    J1,
    Oo1,
    Mm,
    Mf,
    L2,
    M1,
}

struct Constituent {
    name: &'static str,
    argument: Argument,
    /// The corrections it takes, each to a power: the amplitude factor is raised to its size and
    /// the angle multiplied by it.
    nodal: &'static [(Base, f64)],
}

macro_rules! constituents {
    ($($name:literal $argument:expr, $nodal:expr;)*) => {
        const CONSTITUENTS: &[Constituent] =
            &[$(Constituent { name: $name, argument: $argument, nodal: $nodal },)*];
    };
}

use Base::{J1, K1, K2, L2, M1, M2, Mf, Mm, O1, Oo1};

constituents! {
    //       T  s  h  p p1 90
    "M2"   [ 2,-2, 2, 0, 0, 0], &[(M2, 1.0)];
    "S2"   [ 2, 0, 0, 0, 0, 0], &[];
    "N2"   [ 2,-3, 2, 1, 0, 0], &[(M2, 1.0)];
    "K1"   [ 1, 0, 1, 0, 0,-1], &[(K1, 1.0)];
    "M4"   [ 4,-4, 4, 0, 0, 0], &[(M2, 2.0)];
    "O1"   [ 1,-2, 1, 0, 0, 1], &[(O1, 1.0)];
    "M6"   [ 6,-6, 6, 0, 0, 0], &[(M2, 3.0)];
    "MK3"  [ 3,-2, 3, 0, 0,-1], &[(M2, 1.0), (K1, 1.0)];
    "S4"   [ 4, 0, 0, 0, 0, 0], &[];
    "MN4"  [ 4,-5, 4, 1, 0, 0], &[(M2, 2.0)];
    "NU2"  [ 2,-3, 4,-1, 0, 0], &[(M2, 1.0)];
    "S6"   [ 6, 0, 0, 0, 0, 0], &[];
    "MU2"  [ 2,-4, 4, 0, 0, 0], &[(M2, 1.0)];
    "2N2"  [ 2,-4, 2, 2, 0, 0], &[(M2, 1.0)];
    "OO1"  [ 1, 2, 1, 0, 0,-1], &[(Oo1, 1.0)];
    "LAM2" [ 2,-1, 0, 1, 0, 2], &[(M2, 1.0)];
    "S1"   [ 1, 0, 0, 0, 0, 0], &[];
    "M1"   [ 1,-1, 1, 1, 0,-1], &[(M1, 1.0)];
    "J1"   [ 1, 1, 1,-1, 0,-1], &[(J1, 1.0)];
    "MM"   [ 0, 1, 0,-1, 0, 0], &[(Mm, 1.0)];
    "SSA"  [ 0, 0, 2, 0, 0, 0], &[];
    "SA"   [ 0, 0, 1, 0, 0, 0], &[];
    "MSF"  [ 0, 2,-2, 0, 0, 0], &[(M2, -1.0)];
    "MF"   [ 0, 2, 0, 0, 0, 0], &[(Mf, 1.0)];
    "RHO"  [ 1,-3, 3,-1, 0, 1], &[(O1, 1.0)];
    "Q1"   [ 1,-3, 1, 1, 0, 1], &[(O1, 1.0)];
    "T2"   [ 2, 0,-1, 0, 1, 0], &[];
    "R2"   [ 2, 0, 1, 0,-1, 2], &[];
    "2Q1"  [ 1,-4, 1, 2, 0, 1], &[(O1, 1.0)];
    "P1"   [ 1, 0,-1, 0, 0, 1], &[];
    "2SM2" [ 2, 2,-2, 0, 0, 0], &[(M2, -1.0)];
    "M3"   [ 3,-3, 3, 0, 0, 0], &[(M2, 1.5)];
    "L2"   [ 2,-1, 2,-1, 0, 2], &[(L2, 1.0)];
    "2MK3" [ 3,-4, 3, 0, 0, 1], &[(M2, 2.0), (K1, -1.0)];
    "K2"   [ 2, 0, 2, 0, 0, 0], &[(K2, 1.0)];
    "M8"   [ 8,-8, 8, 0, 0, 0], &[(M2, 4.0)];
    "MS4"  [ 4,-2, 2, 0, 0, 0], &[(M2, 1.0)];
}

/// Degrees at 2000-01-01 12:00 and degrees in a Julian century, of the moon, the sun, the lunar
/// perigee, the solar perigee and the moon's node.
const MOON: [f64; 2] = [218.316_447_7, 481_267.881_234_21];
const SUN: [f64; 2] = [280.466_46, 36_000.769_83];
const PERIGEE: [f64; 2] = [83.353_246_5, 4_069.013_728_7];
const SOLAR_PERIGEE: [f64; 2] = [282.937_35, 1.719_46];
const NODE: [f64; 2] = [125.044_52, -1_934.136_261];
/// The obliquity of the ecliptic and the inclination of the moon's orbit to it, degrees.
const OBLIQUITY: f64 = 23.452_3;
const INCLINATION: f64 = 5.145_4;
const DAY_MS: i64 = 86_400_000;
const CENTURY_DAYS: f64 = 36_525.0;
/// 2000-01-01 12:00 UTC.
const EPOCH_MS: i64 = 946_728_000_000;

/// Where the sun and the moon are at an instant, degrees.
struct Sky {
    /// In the order of an [`Argument`].
    angles: [f64; 6],
    node: f64,
}

impl Sky {
    #[allow(clippy::cast_precision_loss)]
    fn at(time: i64) -> Self {
        let centuries = time.saturating_sub(EPOCH_MS) as f64 / DAY_MS as f64 / CENTURY_DAYS;
        let of = |[start, rate]: [f64; 2]| (start + rate * centuries).rem_euclid(360.0);
        // The mean sun is opposite at midnight.
        let hour_angle = time.rem_euclid(DAY_MS) as f64 / DAY_MS as f64 * 360.0 + 180.0;
        Self {
            angles: [
                hour_angle,
                of(MOON),
                of(SUN),
                of(PERIGEE),
                of(SOLAR_PERIGEE),
                90.0,
            ],
            node: of(NODE),
        }
    }
}

/// The amplitude factor and the angle in degrees of each kind of correction, in the order of
/// [`Base`].
fn corrections(sky: &Sky) -> [(f64, f64); 10] {
    let [_, _, _, perigee, _, _] = sky.angles;
    let (omega, i) = (OBLIQUITY.to_radians(), INCLINATION.to_radians());
    // From -180 to 180, so that the half angles below do not jump.
    let node = ((sky.node + 180.0).rem_euclid(360.0) - 180.0).to_radians();
    // The inclination of the moon's orbit to the equator, and the longitudes in the orbit (xi) and
    // on the equator (nu) of their crossing.
    let inclined = (i.cos() * omega.cos() - i.sin() * omega.sin() * node.cos()).acos();
    let half = (node / 2.0).tan();
    let a = (((omega - i) / 2.0).cos() / ((omega + i) / 2.0).cos() * half).atan();
    let b = (((omega - i) / 2.0).sin() / ((omega + i) / 2.0).sin() * half).atan();
    let (nu, xi) = (a - b, node - a - b);
    let (sin, sin_double) = (inclined.sin(), (2.0 * inclined).sin());
    let cos_half = (inclined / 2.0).cos();
    let tan_half = (inclined / 2.0).tan();
    let k1_angle = (sin_double * nu.sin()).atan2(sin_double * nu.cos() + 0.334_7);
    let k2_angle = (sin * sin * (2.0 * nu).sin()).atan2(sin * sin * (2.0 * nu).cos() + 0.072_7);
    // The perigee counted from the crossing.
    let p = perigee.to_radians() - xi;

    let m2 = (cos_half.powi(4) / 0.915_4, 2.0 * xi - 2.0 * nu);
    let o1 = (sin * cos_half * cos_half / 0.380_0, 2.0 * xi - nu);
    let k1 = (
        (0.896_5 * sin_double * sin_double + 0.600_1 * sin_double * nu.cos() + 0.100_6).sqrt(),
        -k1_angle,
    );
    let k2 = (
        (19.044_4 * sin.powi(4) + 2.770_2 * sin * sin * (2.0 * nu).cos() + 0.098_1).sqrt(),
        -k2_angle,
    );
    let j1 = (sin_double / 0.721_4, -nu);
    let oo1 = (
        sin * (inclined / 2.0).sin().powi(2) / 0.016_40,
        -2.0 * xi - nu,
    );
    let mm = ((2.0 / 3.0 - sin * sin) / 0.502_1, 0.0);
    let mf = (sin * sin / 0.157_8, -2.0 * xi);
    let r = (2.0 * p)
        .sin()
        .atan2(1.0 / (6.0 * tan_half * tan_half) - (2.0 * p).cos());
    let l2 = (
        m2.0 * (1.0 - 12.0 * tan_half * tan_half * (2.0 * p).cos() + 36.0 * tan_half.powi(4))
            .sqrt(),
        m2.1 - r,
    );
    let q = ((5.0 * inclined.cos() - 1.0) * p.sin()).atan2((7.0 * inclined.cos() + 1.0) * p.cos());
    let m1 = (
        o1.0 * (2.31 + 1.435 * (2.0 * p).cos()).sqrt(),
        // The argument counts the perigee, so only what Q differs from it is left.
        q - p + xi - nu,
    );
    [m2, o1, k1, k2, j1, oo1, mm, mf, l2, m1].map(|(factor, angle)| {
        // Each angle is small, or a whole turn from being so.
        let turn = std::f64::consts::TAU;
        let angle = (angle + turn / 2.0).rem_euclid(turn) - turn / 2.0;
        (factor, angle.to_degrees())
    })
}

/// The furthest a mean or an amplitude is from nothing, m or m/s: no tide comes near it.
const MOST: f64 = 100.0;

/// A constituent that is not one of the 37, as a file defines it.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// Times of the lunar day and of the mean longitudes of the moon, the sun, the lunar perigee,
    /// the moon's node backwards and the solar perigee, and quarter turns.
    pub doodson: [i8; 7],
    /// The known constituents whose nodal corrections it takes, each how many times.
    pub members: Vec<(String, f64)>,
}

/// The most members a line has, and the most times one is taken.
const MOST_MEMBERS: usize = 16;

/// The argument and the corrections of a line; `None` where it is not one.
fn defined(line: &Line) -> Option<(Argument, Vec<(Base, f64)>)> {
    if line.members.len() > MOST_MEMBERS {
        return None;
    }
    let mut nodal = Vec::new();
    for (name, times) in &line.members {
        let known = CONSTITUENTS.iter().find(|known| known.name == name)?;
        if times.is_nan() || times.abs() > 16.0 {
            return None;
        }
        nodal.extend(
            known
                .nodal
                .iter()
                .map(|&(base, power)| (base, power * times)),
        );
    }
    // The node is not among the angles; no tidal line turns with it alone.
    let [day, moon, sun, perigee, 0, solar, quarters] = line.doodson else {
        return None;
    };
    let argument = [
        day,
        moon.checked_sub(day)?,
        sun.checked_add(day)?,
        perigee,
        solar,
        quarters,
    ];
    Some((argument, nodal))
}

/// The line of one of the 37, as [`Line::doodson`] has it.
#[must_use]
pub fn doodson(name: &str) -> Option<[i8; 7]> {
    let found = CONSTITUENTS.iter().find(|known| known.name == name)?;
    let [day, moon, sun, perigee, solar, quarters] = found.argument;
    Some([day, moon + day, sun - day, perigee, 0, solar, quarters])
}

#[derive(Debug, Clone, PartialEq)]
struct Term {
    name: String,
    argument: Argument,
    nodal: Vec<(Base, f64)>,
    amplitude: f64,
    /// The Greenwich phase, degrees.
    phase: f64,
}

/// The mean level or flow of a station and its constituents.
#[derive(Debug, Clone, PartialEq)]
pub struct Harmonics {
    mean: f64,
    terms: Vec<Term>,
}

impl Harmonics {
    /// A station with this mean level or flow and no constituents yet; `None` for a mean that
    /// is not a level or a flow.
    #[must_use]
    pub fn new(mean: f64) -> Option<Self> {
        (mean.abs() <= MOST).then(|| Self {
            mean,
            terms: Vec::new(),
        })
    }

    /// Adds a constituent by NOAA's name, with its Greenwich phase in radians; `false`, and
    /// nothing added, for a name that is not known or is there already, or a number that is not
    /// one of a tide.
    pub fn add(&mut self, name: &str, amplitude: f64, phase: f64) -> bool {
        let found = CONSTITUENTS.iter().find(|known| known.name == name);
        found.is_some_and(|known| {
            let of = (known.argument, known.nodal.to_vec());
            self.push(name, of, amplitude, phase)
        })
    }

    /// Adds a constituent by its line, under a name of its own, as [`Self::add`] does.
    pub fn add_line(&mut self, name: &str, line: &Line, amplitude: f64, phase: f64) -> bool {
        defined(line).is_some_and(|of| self.push(name, of, amplitude, phase))
    }

    fn push(
        &mut self,
        name: &str,
        (argument, nodal): (Argument, Vec<(Base, f64)>),
        amplitude: f64,
        phase: f64,
    ) -> bool {
        let usable = amplitude.abs() <= MOST
            && phase.is_finite()
            && self.terms.iter().all(|term| term.name != name);
        if usable {
            self.terms.push(Term {
                name: name.to_owned(),
                argument,
                nodal,
                amplitude,
                phase: phase.rem_euclid(std::f64::consts::TAU).to_degrees(),
            });
        }
        usable
    }

    /// The lowest and highest that the constants can ever give: each constituent at the largest
    /// amplitude that the 18.6 years of the moon's node make of it (SPEC-0283).
    #[must_use]
    pub fn bounds(&self) -> (f64, f64) {
        const DAY: i64 = 86_400_000;
        let mut largest = vec![0.0_f64; self.terms.len()];
        // Every 30 days over 19 years; the corrections change far more slowly.
        for step in 0..=231 {
            let corrections = corrections(&Sky::at(step * 30 * DAY));
            for (most, term) in largest.iter_mut().zip(&self.terms) {
                let factor = term.nodal.iter().fold(1.0, |factor, &(base, power)| {
                    factor * corrections[base as usize].0.powf(power.abs())
                });
                *most = most.max(factor * term.amplitude.abs());
            }
        }
        let swing: f64 = largest.iter().sum();
        (self.mean - swing, self.mean + swing)
    }

    /// The height, or the speed along the flood axis, at a time in milliseconds since 1970 UTC.
    #[must_use]
    pub fn at(&self, time: i64) -> f64 {
        let sky = Sky::at(time);
        let corrections = corrections(&sky);
        self.terms.iter().fold(self.mean, |sum, term| {
            let (mut factor, mut angle) = (1.0, argument(term.argument, &sky));
            for &(base, power) in &term.nodal {
                let (of_factor, of_angle) = corrections[base as usize];
                factor *= of_factor.powf(power.abs());
                angle += power * of_angle;
            }
            sum + factor * term.amplitude * (angle - term.phase).to_radians().cos()
        })
    }
}

/// The astronomical argument of a constituent, degrees.
fn argument(of: Argument, sky: &Sky) -> f64 {
    of.iter()
        .zip(sky.angles)
        .map(|(&times, angle)| f64::from(times) * angle)
        .sum()
}

/// How fast a constituent turns, degrees an hour; `None` for a name that is not known.
#[must_use]
pub fn speed(name: &str) -> Option<f64> {
    let constituent = CONSTITUENTS.iter().find(|known| known.name == name)?;
    let century = CENTURY_DAYS * 24.0;
    let rates = [
        15.0,
        MOON[1] / century,
        SUN[1] / century,
        PERIGEE[1] / century,
        SOLAR_PERIGEE[1] / century,
        0.0,
    ];
    Some(
        constituent
            .argument
            .iter()
            .zip(rates)
            .map(|(&times, rate)| f64::from(times) * rate)
            .sum(),
    )
}
