//! The variation of a compass from a model of the Earth's magnetic field (SPEC-0148).
//!
//! A [`Model`] is made from the bytes of a World Magnetic Model coefficient file. It does not change
//! after that and needs no clock, input or network: the caller gives the position, height and date.
//! Variation is east positive, so a magnetic course is the true course less the variation.

use std::fmt;

use crate::{Angle, Distance, Leg, Position};

/// The degree of the World Magnetic Model.
const DEGREE: usize = 12;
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

type Table = [[f64; DEGREE + 1]; DEGREE + 1];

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
    /// A term of the degree 12 model is not there.
    Missing,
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
            ModelError::CutShort => write!(f, "the file is cut short"),
        }
    }
}

impl std::error::Error for ModelError {}

/// A World Magnetic Model of degree 12.
#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    name: String,
    epoch: f64,
    /// Gauss coefficients at the epoch, in nT, by degree and order.
    g: Table,
    h: Table,
    /// Their change in a year.
    g_change: Table,
    h_change: Table,
}

impl Model {
    /// The World Magnetic Model 2025, which the program carries. An error would be a fault of the
    /// build, which the tests rule out.
    pub fn built_in() -> Result<Self, ModelError> {
        Self::read(include_bytes!("../data/WMM.COF"))
    }

    /// The model of a coefficient file.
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
        let zero: Table = [[0.0; DEGREE + 1]; DEGREE + 1];
        let mut model = Model {
            name,
            epoch,
            g: zero,
            h: zero,
            g_change: zero,
            h_change: zero,
        };
        let mut given = [[false; DEGREE + 1]; DEGREE + 1];
        for (index, line) in lines {
            let number = index + 1;
            if line.trim_start().starts_with("9999") {
                // Every degree from 1 has one term more than its degree.
                let terms = given.iter().flatten().filter(|given| **given).count();
                return if terms == DEGREE * (DEGREE + 3) / 2 {
                    Ok(model)
                } else {
                    Err(ModelError::Missing)
                };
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
            if n == 0 || n > DEGREE || m > n || words.next().is_some() {
                return Err(ModelError::Line(number));
            }
            if std::mem::replace(&mut given[n][m], true) {
                return Err(ModelError::Twice(number));
            }
            model.g[n][m] = g;
            model.h[n][m] = h;
            model.g_change[n][m] = g_change;
            model.h_change[n][m] = h_change;
        }
        Err(ModelError::CutShort)
    }

    /// The name the file gives the model.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The year the coefficients are for.
    pub fn epoch(&self) -> f64 {
        self.epoch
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
            // NOAA's error model of the World Magnetic Model 2025.
            uncertainty: Angle::from_degrees(0.26_f64.hypot(5_417.0 / horizontal)),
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
        let mut p: Table = [[0.0; DEGREE + 1]; DEGREE + 1];
        let mut dp: Table = [[0.0; DEGREE + 1]; DEGREE + 1];
        p[0][0] = 1.0;
        for n in 1..=DEGREE {
            let k = if n == 1 {
                1.0
            } else {
                ((2 * n - 1) as f64 / (2 * n) as f64).sqrt()
            };
            p[n][n] = k * s * p[n - 1][n - 1];
            dp[n][n] = k * (s * dp[n - 1][n - 1] - x * p[n - 1][n - 1]);
            for m in 0..n {
                let under = ((n * n - m * m) as f64).sqrt();
                let odd = (2 * n - 1) as f64;
                let (two_p, two_dp) = if n >= m + 2 {
                    let back = (((n - 1) * (n - 1) - m * m) as f64).sqrt();
                    (back * p[n - 2][m], back * dp[n - 2][m])
                } else {
                    (0.0, 0.0)
                };
                p[n][m] = (odd * x * p[n - 1][m] - two_p) / under;
                dp[n][m] = (odd * (s * p[n - 1][m] + x * dp[n - 1][m]) - two_dp) / under;
            }
        }

        let (mut north, mut east, mut down) = (0.0, 0.0, 0.0);
        let ratio = REFERENCE_RADIUS_M / radius;
        let mut power = ratio * ratio;
        for n in 1..=DEGREE {
            power *= ratio;
            for m in 0..=n {
                let g = self.g[n][m] + years * self.g_change[n][m];
                let h = self.h[n][m] + years * self.h_change[n][m];
                let (sin, cos) = (m as f64 * longitude).sin_cos();
                let along = g * cos + h * sin;
                north -= power * along * dp[n][m];
                east += power * m as f64 * (g * sin - h * cos) * p[n][m] / s;
                down -= (n + 1) as f64 * power * along * p[n][m];
            }
        }
        // Back to north along the ellipsoid.
        let tilt = geocentric - latitude;
        (north * tilt.cos() - down * tilt.sin(), east)
    }
}

#[cfg(test)]
mod tests;
