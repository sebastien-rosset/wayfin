//! The variation of a compass from a model of the Earth's magnetic field (SPEC-0148).
//!
//! A [`Model`] is made from the bytes of a World Magnetic Model coefficient file. It does not change
//! after that and needs no clock, input or network: the caller gives the position, height and date.
//! Variation is east positive, so a magnetic course is the true course less the variation.

use std::fmt;

use crate::{Angle, Distance, Leg, Position};

/// The degrees of the published models, and the fixed part (degrees) and the part over the horizontal
/// field (degrees nT) of the uncertainty that NOAA gives for each: the World Magnetic Model 2025 and
/// its high resolution form.
const DEGREES: [(usize, f64, f64); 2] = [(12, 0.26, 5_417.0), (133, 0.25, 5_205.0)];
/// The highest of them.
const MOST_DEGREE: usize = 133;
/// NOAA's error model of a model: that of its degree, and for the degree 12 models before 2025 the
/// one published with them.
fn error_model(epoch: f64, degree: usize) -> (f64, f64) {
    match () {
        () if degree > DEGREES[0].0 => (DEGREES[1].1, DEGREES[1].2),
        () if epoch < 2020.0 => (0.23, 5_430.0),
        () if epoch < 2025.0 => (0.26, 5_625.0),
        () => (DEGREES[0].1, DEGREES[0].2),
    }
}

/// How long a model holds from its epoch, in years.
const YEARS_VALID: f64 = 5.0;
/// NOAA's blackout zone: under this horizontal field a compass is useless, in nT.
const BLACKOUT_NT: f64 = 2_000.0;
/// NOAA's caution zone, in nT.
const CAUTION_NT: f64 = 6_000.0;
/// The radius the coefficients are for, in metres.
const REFERENCE_RADIUS_M: f64 = 6_371_200.0;
/// The WGS84 ellipsoid.
const EQUATORIAL_RADIUS_M: f64 = 6_378_137.0;
const FLATTENING: f64 = 1.0 / 298.257_223_563;
/// The east component is divided by the cosine of the latitude, so a pole is taken this near.
const NEAREST_POLE_DEG: f64 = 90.0 - 1e-7;

/// The place of the term of degree `n` and order `m` in a list that has every `m` up to `n`.
const fn at_term(n: usize, m: usize) -> usize {
    n * (n + 1) / 2 + m
}

/// One term: its Gauss coefficients at the epoch, in nT, and their change in a year.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Term {
    g: f64,
    h: f64,
    g_change: f64,
    h_change: f64,
}

/// A moment as a year with its part gone, such as 2026.5.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Date(f64);

impl Date {
    /// A date from a year with a fraction. `None` unless finite.
    pub fn from_year(year: f64) -> Option<Self> {
        year.is_finite().then_some(Date(year))
    }

    /// The start of a day of the calendar. `None` for a day that does not exist.
    pub fn from_day(year: i32, month: u32, day: u32) -> Option<Self> {
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let lengths = [
            31,
            if leap { 29 } else { 28 },
            31,
            30,
            31,
            30,
            31,
            31,
            30,
            31,
            30,
            31,
        ];
        let index = usize::try_from(month.checked_sub(1)?).ok()?;
        let length = *lengths.get(index)?;
        if day == 0 || day > length {
            return None;
        }
        let gone: u32 = lengths.iter().take(index).sum::<u32>() + day - 1;
        let days = if leap { 366.0 } else { 365.0 };
        Some(Date(f64::from(year) + f64::from(gone) / days))
    }

    /// The moment that many seconds after 1970 began (UTC), held within some 30 000 years of it.
    pub fn from_unix_seconds(seconds: i64) -> Self {
        // The mean year of the calendar is exact enough: the field moves in a day by nothing.
        const YEAR: f64 = 365.2425 * 86_400.0;
        // So that no sum below can overflow.
        let seconds = seconds.clamp(-1_000_000_000_000, 1_000_000_000_000);
        let mut year = 1970 + (seconds as f64 / YEAR).floor() as i64;
        let start = |year: i64| {
            let before = year - 1;
            let leaps = before.div_euclid(4) - before.div_euclid(100) + before.div_euclid(400);
            // 477 leap years came before 1970.
            ((year - 1970) * 365 + leaps - 477) * 86_400
        };
        while start(year) > seconds {
            year -= 1;
        }
        while start(year + 1) <= seconds {
            year += 1;
        }
        let part = (seconds - start(year)) as f64 / (start(year + 1) - start(year)) as f64;
        Date(year as f64 + part)
    }

    /// The year with its fraction.
    pub fn year(self) -> f64 {
        self.0
    }
}

/// What the model says at a place and date.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Variation {
    /// From true to magnetic north, east positive, in (-π, π].
    pub variation: Angle,
    /// The strength of the horizontal field, in tesla.
    pub horizontal_intensity: f64,
    /// One standard deviation of the variation.
    pub uncertainty: Angle,
    /// The date is past the years the model holds for.
    pub out_of_date: bool,
    /// The place is in NOAA's caution zone, near a magnetic pole.
    pub compass_unreliable: bool,
}

/// Why the model gives no variation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoVariation {
    /// The date is before the model's epoch.
    BeforeEpoch,
    /// The place is in NOAA's blackout zone, where a compass does not work.
    Blackout,
}

/// The courses of a leg at one place on it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LegCourse {
    /// The place on the leg.
    pub position: Position,
    /// The course from true north there, in [0, 2π).
    pub true_course: Angle,
    /// The magnetic course there, or why there is none.
    pub magnetic: Result<MagneticCourse, NoVariation>,
}

/// A course from magnetic north, and the variation that gave it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MagneticCourse {
    /// The true course less the variation, in [0, 2π).
    pub course: Angle,
    /// The variation used.
    pub variation: Variation,
}

/// Why a leg has no course.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoCourse {
    /// The distance is not on the leg.
    OffTheLeg,
    /// The leg starts where it ends.
    NoLength,
}

/// Why a coefficient file is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelError {
    /// The file is not text.
    NotText,
    /// The first line does not give the epoch and the name.
    Header,
    /// This line is not the degree, order and four finite numbers.
    Line(usize),
    /// This line gives a term a second time.
    Twice(usize),
    /// A term of the model's degree is not there.
    Missing,
    /// No published model has this degree.
    Degree(usize),
    /// The line of nines that ends the file is not there.
    CutShort,
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ModelError::NotText => write!(f, "not a text file"),
            ModelError::Header => write!(f, "the first line gives no epoch and name"),
            ModelError::Line(line) => write!(f, "line {line} is not a term of the model"),
            ModelError::Twice(line) => write!(f, "line {line} gives a term a second time"),
            ModelError::Missing => write!(f, "a term of the model is missing"),
            ModelError::Degree(degree) => write!(f, "a model of degree {degree} is not known"),
            ModelError::CutShort => write!(f, "the file is cut short"),
        }
    }
}

impl std::error::Error for ModelError {}

/// The year, month and day of a date written `MM/DD/YYYY`.
fn release_date(text: &str) -> Option<(u16, u8, u8)> {
    let mut parts = text.split('/');
    let month = parts.next()?.parse().ok()?;
    let day = parts.next()?.parse().ok()?;
    let year = parts.next()?.parse().ok()?;
    parts.next().is_none().then_some((year, month, day))
}

/// A World Magnetic Model, of degree 12 or the high resolution one of degree 133.
#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    name: String,
    epoch: f64,
    /// Year, month and day, where the file's first line gives them.
    released: Option<(u16, u8, u8)>,
    degree: usize,
    /// By [`at_term`].
    terms: Vec<Term>,
}

impl Model {
    /// The World Magnetic Model 2025, which the program carries. An error would be a fault of the
    /// build, which the tests rule out.
    pub fn built_in() -> Result<Self, ModelError> {
        Self::read(Self::BUILT_IN_FILE)
    }

    /// The file of [`Model::built_in`], as published.
    pub const BUILT_IN_FILE: &'static [u8] = include_bytes!("../data/WMM.COF");

    /// The model of a coefficient file, whose terms say its degree.
    pub fn read(bytes: &[u8]) -> Result<Self, ModelError> {
        let text = std::str::from_utf8(bytes).map_err(|_| ModelError::NotText)?;
        let mut lines = text.lines().enumerate();
        let (_, header) = lines.next().ok_or(ModelError::Header)?;
        let mut words = header.split_whitespace();
        let epoch: f64 = words
            .next()
            .and_then(|word| word.parse().ok())
            .filter(|year| (1900.0..=2200.0).contains(year))
            .ok_or(ModelError::Header)?;
        let name = words.next().ok_or(ModelError::Header)?.to_owned();
        let released = words.next().and_then(release_date);
        let mut terms = vec![None; at_term(MOST_DEGREE + 1, 0)];
        let (mut degree, mut read) = (0, 0);
        for (index, line) in lines {
            let number = index + 1;
            if line.trim_start().starts_with("9999") {
                if !DEGREES.iter().any(|known| known.0 == degree) {
                    return Err(ModelError::Degree(degree));
                }
                // All but the term of degree 0, which no field has.
                if read != at_term(degree + 1, 0) - 1 {
                    return Err(ModelError::Missing);
                }
                terms.truncate(at_term(degree + 1, 0));
                return Ok(Model {
                    name,
                    epoch,
                    released,
                    degree,
                    terms: terms.into_iter().map(Option::unwrap_or_default).collect(),
                });
            }
            let mut words = line.split_whitespace();
            let mut index = || words.next().and_then(|word| word.parse::<usize>().ok());
            let (Some(n), Some(m)) = (index(), index()) else {
                return Err(ModelError::Line(number));
            };
            let mut value = || {
                words
                    .next()
                    .and_then(|word| word.parse::<f64>().ok())
                    // No term of the Earth's field comes near this.
                    .filter(|value| value.abs() <= 1e6)
            };
            let (Some(g), Some(h), Some(g_change), Some(h_change)) =
                (value(), value(), value(), value())
            else {
                return Err(ModelError::Line(number));
            };
            if n == 0 || n > MOST_DEGREE || m > n || words.next().is_some() {
                return Err(ModelError::Line(number));
            }
            let Some(term) = terms.get_mut(at_term(n, m)) else {
                return Err(ModelError::Line(number));
            };
            let new = Term {
                g,
                h,
                g_change,
                h_change,
            };
            if term.replace(new).is_some() {
                return Err(ModelError::Twice(number));
            }
            degree = degree.max(n);
            read += 1;
        }
        Err(ModelError::CutShort)
    }

    /// The degree of its terms.
    pub fn degree(&self) -> usize {
        self.degree
    }

    /// The name the file gives the model.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The year the coefficients are for.
    pub fn epoch(&self) -> f64 {
        self.epoch
    }

    /// Year, month and day of its release, where the file gives them.
    pub fn released(&self) -> Option<(u16, u8, u8)> {
        self.released
    }

    /// Whether the model was made before another: of an earlier epoch, or of the same epoch and
    /// degree and released on an earlier day.
    pub fn older_than(&self, other: &Model) -> bool {
        self.epoch < other.epoch
            || (self.epoch == other.epoch
                && self.degree == other.degree
                && matches!((self.released, other.released), (Some(own), Some(its)) if own < its))
    }

    /// The last year the model holds for.
    pub fn valid_until(&self) -> f64 {
        self.epoch + YEARS_VALID
    }

    /// The variation at a position, a height above the ellipsoid and a date.
    pub fn variation(
        &self,
        position: Position,
        height: Distance,
        date: Date,
    ) -> Result<Variation, NoVariation> {
        if date.year() < self.epoch {
            return Err(NoVariation::BeforeEpoch);
        }
        let (north, east) = self.horizontal(position, height.metres(), date.year() - self.epoch);
        let horizontal = north.hypot(east);
        // Also refuses what is not a number, from a height without sense.
        if !(horizontal.is_finite() && horizontal >= BLACKOUT_NT) {
            return Err(NoVariation::Blackout);
        }
        Ok(Variation {
            variation: Angle::from_radians(east.atan2(north)),
            horizontal_intensity: horizontal * 1e-9,
            uncertainty: {
                let (fixed, over) = error_model(self.epoch, self.degree);
                Angle::from_degrees(fixed.hypot(over / horizontal))
            },
            out_of_date: date.year() > self.valid_until(),
            compass_unreliable: horizontal < CAUTION_NT,
        })
    }

    /// The true and magnetic courses of a leg at a distance from its start.
    pub fn course_at(
        &self,
        leg: &Leg,
        distance: Distance,
        height: Distance,
        date: Date,
    ) -> Result<LegCourse, NoCourse> {
        let length = leg.length().metres();
        if length == 0.0 {
            return Err(NoCourse::NoLength);
        }
        if !(0.0..=length).contains(&distance.metres()) {
            return Err(NoCourse::OffTheLeg);
        }
        let (position, course) = leg.place(distance).ok_or(NoCourse::OffTheLeg)?;
        let turn = std::f64::consts::TAU;
        let true_course = course.radians().rem_euclid(turn);
        let magnetic = self.variation(position, height, date).map(|variation| {
            let course = (true_course - variation.variation.radians()).rem_euclid(turn);
            MagneticCourse {
                course: Angle::from_radians(course),
                variation,
            }
        });
        Ok(LegCourse {
            position,
            true_course: Angle::from_radians(true_course),
            magnetic,
        })
    }

    /// The north and east parts of the field, in nT, `years` after the epoch.
    fn horizontal(&self, position: Position, height: f64, years: f64) -> (f64, f64) {
        let latitude = position
            .latitude_degrees()
            .clamp(-NEAREST_POLE_DEG, NEAREST_POLE_DEG)
            .to_radians();
        let longitude = position.longitude_radians();
        // From the latitude on the ellipsoid to the one seen from the Earth's centre.
        let eccentricity = FLATTENING * (2.0 - FLATTENING);
        let (sine, cosine) = latitude.sin_cos();
        let curvature = EQUATORIAL_RADIUS_M / (1.0 - eccentricity * sine * sine).sqrt();
        let out = (curvature + height) * cosine;
        let up = (curvature * (1.0 - eccentricity) + height) * sine;
        let radius = out.hypot(up);
        let geocentric = up.atan2(out);
        let (x, s) = geocentric.sin_cos();

        // Schmidt semi-normalised Legendre functions of x, and their change with the latitude.
        let mut p = vec![0.0; self.terms.len()];
        let mut dp = vec![0.0; self.terms.len()];
        p[0] = 1.0;
        for n in 1..=self.degree {
            let k = if n == 1 {
                1.0
            } else {
                ((2 * n - 1) as f64 / (2 * n) as f64).sqrt()
            };
            let (own, last) = (at_term(n, n), at_term(n - 1, n - 1));
            p[own] = k * s * p[last];
            dp[own] = k * (s * dp[last] - x * p[last]);
            for m in 0..n {
                let under = ((n * n - m * m) as f64).sqrt();
                let odd = (2 * n - 1) as f64;
                let (two_p, two_dp) = if n >= m + 2 {
                    let back = (((n - 1) * (n - 1) - m * m) as f64).sqrt();
                    let before = at_term(n - 2, m);
                    (back * p[before], back * dp[before])
                } else {
                    (0.0, 0.0)
                };
                let one = at_term(n - 1, m);
                p[at_term(n, m)] = (odd * x * p[one] - two_p) / under;
                dp[at_term(n, m)] = (odd * (s * p[one] + x * dp[one]) - two_dp) / under;
            }
        }
        let turns: Vec<(f64, f64)> = (0..=self.degree)
            .map(|m| (m as f64 * longitude).sin_cos())
            .collect();

        let (mut north, mut east, mut down) = (0.0, 0.0, 0.0);
        let ratio = REFERENCE_RADIUS_M / radius;
        let mut power = ratio * ratio;
        for n in 1..=self.degree {
            power *= ratio;
            for (m, &(sin, cos)) in turns.iter().enumerate().take(n + 1) {
                let at = at_term(n, m);
                let term = self.terms[at];
                let g = term.g + years * term.g_change;
                let h = term.h + years * term.h_change;
                let along = g * cos + h * sin;
                north -= power * along * dp[at];
                east += power * m as f64 * (g * sin - h * cos) * p[at] / s;
                down -= (n + 1) as f64 * power * along * p[at];
            }
        }
        // Back to north along the ellipsoid.
        let tilt = geocentric - latitude;
        (north * tilt.cos() - down * tilt.sin(), east)
    }
}

/// Models of different years, of which each date has one that answers.
#[derive(Debug, Clone, Default)]
pub struct Models(
    /// By epoch, and among equal epochs in the order they were added.
    Vec<Model>,
);

impl Models {
    /// The built-in models: the current one, and those of the years before it from 2015.
    pub fn built_in() -> Result<Self, ModelError> {
        Ok(Self::default()
            .with(Model::read(include_bytes!("../data/WMM2015v2.COF"))?)
            .with(Model::read(include_bytes!("../data/WMM2020.COF"))?)
            .with(Model::built_in()?))
    }

    /// With one more model. It answers in place of one of the same epoch and no higher degree.
    #[must_use]
    pub fn with(mut self, model: Model) -> Self {
        let place = self.0.partition_point(|held| {
            held.epoch < model.epoch || (held.epoch == model.epoch && held.degree <= model.degree)
        });
        self.0.insert(place, model);
        self
    }

    /// Whether one of these is a later release of a model: of its epoch and degree.
    pub fn supersedes(&self, model: &Model) -> bool {
        self.0.iter().any(|held| {
            held.epoch == model.epoch && held.degree == model.degree && model.older_than(held)
        })
    }

    /// The model of a date: the one with the latest epoch not after it, or else the earliest,
    /// which says that the date is before it. `None` when there is no model.
    pub fn on(&self, date: Date) -> Option<&Model> {
        let after = self.0.partition_point(|model| model.epoch <= date.year());
        self.0.get(after.saturating_sub(1))
    }
}

#[cfg(test)]
mod tests;
