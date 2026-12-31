//! Lambert conformal grids on a sphere (GRIB2 template 3.30), and their resampling to a grid of
//! latitude and longitude (SPEC-0224).

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};
use std::hash::{Hash, Hasher};

use geodesy::Angle;

use super::Grid;

/// The closest and the widest spacing of points that are read, in metres.
const SPACING: std::ops::RangeInclusive<f64> = 100.0..=100_000.0;

/// The most points of latitude and longitude taken for each point of a file, and beside those: a
/// narrow strip set aslant takes several.
const MOST_FOR_EACH: usize = 8;
const MOST_BESIDE: usize = 10_000;

/// What section 3 says of a Lambert grid, in degrees and metres.
#[derive(Debug, Clone, Copy)]
pub(super) struct Said {
    pub radius: f64,
    pub columns: usize,
    pub rows: usize,
    /// Latitude and longitude of the first point, the south western one.
    pub first: (f64, f64),
    /// The longitude that points straight up on the plane.
    pub central: f64,
    /// Where the spacing is true, and the two parallels where the cone cuts the sphere.
    pub true_at: f64,
    pub parallels: (f64, f64),
    pub spacing: (f64, f64),
}

/// A Lambert grid and how to find a place on it. The points go east, then north.
#[derive(Debug, Clone, Copy)]
pub(super) struct Lambert {
    pub columns: usize,
    pub rows: usize,
    /// The first point on the plane, from the pole, and the spacing, in metres.
    origin: (f64, f64),
    spacing: (f64, f64),
    /// How much of a turn of longitude the cone takes.
    cone: f64,
    /// The radius at the equator on the plane, times the tangent that goes with it.
    reach: f64,
    central: f64,
    /// Whether winds are along the axes of the grid.
    pub turns: bool,
}

/// An angle brought into -π up to π.
fn half_turn(angle: f64) -> f64 {
    (angle + PI).rem_euclid(TAU) - PI
}

/// The tangent that the projection raises to the power of the cone.
fn tangent(latitude: f64) -> f64 {
    (FRAC_PI_4 + latitude / 2.0).tan()
}

impl Lambert {
    /// The grid, and the grid of latitude and longitude its fields are resampled to; `None` for a
    /// grid that is not read, or one of more than `most` points once resampled.
    pub fn new(said: Said, turns: bool, most: usize) -> Option<(Self, Grid)> {
        let parallels = [said.parallels.0, said.parallels.1];
        // The cone of the northern hemisphere, with the spacing true where it cuts the sphere.
        let north = parallels.iter().all(|p| *p > 0.0 && *p < 89.0);
        let true_there = parallels.iter().any(|p| (p - said.true_at).abs() < 1e-6);
        let spaced = SPACING.contains(&said.spacing.0) && SPACING.contains(&said.spacing.1);
        if !(north && true_there && spaced && said.columns >= 2 && said.rows >= 2) {
            return None;
        }
        if !(said.first.0.abs() < 89.0 && (6.0e6..7.0e6).contains(&said.radius)) {
            return None;
        }
        let (one, two) = (parallels[0].to_radians(), parallels[1].to_radians());
        let cone = if (one - two).abs() < 1e-9 {
            one.sin()
        } else {
            (one.cos() / two.cos()).ln() / (tangent(two) / tangent(one)).ln()
        };
        let reach = said.radius * one.cos() * tangent(one).powf(cone) / cone;
        let mut lambert = Self {
            columns: said.columns,
            rows: said.rows,
            origin: (0.0, 0.0),
            spacing: said.spacing,
            cone,
            reach,
            central: said.central.to_radians(),
            turns,
        };
        lambert.origin = lambert.project(said.first.0.to_radians(), said.first.1.to_radians());
        let points = lambert.columns.saturating_mul(lambert.rows);
        let warranted = points.saturating_mul(MOST_FOR_EACH) + MOST_BESIDE.min(most);
        let grid = lambert.covering(said.radius, most.min(warranted))?;
        Some((lambert, grid))
    }

    /// A place on the plane, in metres from the pole.
    fn project(&self, latitude: f64, longitude: f64) -> (f64, f64) {
        let from_pole = self.reach / tangent(latitude).powf(self.cone);
        let around = self.cone * half_turn(longitude - self.central);
        (from_pole * around.sin(), -from_pole * around.cos())
    }

    /// The grid of latitude and longitude around all the points, of about the same spacing.
    // The counts are checked against the limit before they are cast.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn covering(&self, radius: f64, most: usize) -> Option<Grid> {
        let (width, height) = (
            (self.columns - 1) as f64 * self.spacing.0,
            (self.rows - 1) as f64 * self.spacing.1,
        );
        let (x0, y0) = self.origin;
        // A grid around the pole has no west and east.
        if x0 <= 0.0 && x0 + width >= 0.0 && y0 <= 0.0 && y0 + height >= 0.0 {
            return None;
        }
        let mut south = f64::MAX;
        let mut north = f64::MIN;
        let mut west = f64::MAX;
        let mut east = f64::MIN;
        // The edges hold the extremes.
        let across = (0..self.columns).flat_map(|i| [(i, 0), (i, self.rows - 1)]);
        let up = (0..self.rows).flat_map(|j| [(0, j), (self.columns - 1, j)]);
        for (i, j) in across.chain(up) {
            let x = x0 + i as f64 * self.spacing.0;
            let y = y0 + j as f64 * self.spacing.1;
            let tangent = (self.reach / x.hypot(y)).powf(1.0 / self.cone);
            let latitude = (2.0 * tangent.atan() - FRAC_PI_2).to_degrees();
            // From the central longitude, so that nothing wraps.
            let longitude = (x.atan2(-y) / self.cone).to_degrees();
            (south, north) = (south.min(latitude), north.max(latitude));
            (west, east) = (west.min(longitude), east.max(longitude));
        }
        let degree = radius * PI / 180.0;
        let step =
            ((self.spacing.0.min(self.spacing.1) / degree * 1_000.0).round() / 1_000.0).max(0.001);
        let central = half_turn(self.central).to_degrees();
        let first_row = (south / step).floor();
        let first_column = ((central + west) / step).floor();
        let rows = (north / step).ceil() - first_row + 1.0;
        let columns = ((central + east) / step).ceil() - first_column + 1.0;
        let points = rows * columns;
        if !(points >= 1.0 && points <= most as f64 && columns * step < 360.0) {
            return None;
        }
        let mut west = first_column * step;
        // Only a grid across the antimeridian is brought into range.
        if !(-180.0..180.0).contains(&west) {
            west = (west + 180.0).rem_euclid(360.0) - 180.0;
        }
        Some(Grid {
            south: Angle::from_degrees(first_row * step),
            west: Angle::from_degrees(west),
            latitude_step: Angle::from_degrees(step),
            longitude_step: Angle::from_degrees(step),
            rows: rows as usize,
            columns: columns as usize,
        })
    }

    /// Each point of `grid`: the four file points around it with their weights, and the angle
    /// from the grid's axes to true east and north there. `None` outside the file's grid.
    // Indexes are checked against the counts before they are cast.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn around(&self, grid: Grid) -> impl Iterator<Item = Option<([(usize, f64); 4], f64)>> + '_ {
        (0..grid.rows * grid.columns).map(move |at| {
            let (row, column) = (at / grid.columns, at % grid.columns);
            let latitude = grid.south.degrees() + row as f64 * grid.latitude_step.degrees();
            let longitude = grid.west.degrees() + column as f64 * grid.longitude_step.degrees();
            let (latitude, longitude) = (latitude.to_radians(), longitude.to_radians());
            let (x, y) = self.project(latitude, longitude);
            let along = (x - self.origin.0) / self.spacing.0;
            let up = (y - self.origin.1) / self.spacing.1;
            let within = |at: f64, count: usize| at >= -1e-6 && at <= (count - 1) as f64 + 1e-6;
            if !(within(along, self.columns) && within(up, self.rows)) {
                return None;
            }
            let i = (along.max(0.0) as usize).min(self.columns - 2);
            let j = (up.max(0.0) as usize).min(self.rows - 2);
            let (a, b) = (
                (along - i as f64).clamp(0.0, 1.0),
                (up - j as f64).clamp(0.0, 1.0),
            );
            let first = j * self.columns + i;
            let points = [
                (first, (1.0 - a) * (1.0 - b)),
                (first + 1, a * (1.0 - b)),
                (first + self.columns, (1.0 - a) * b),
                (first + self.columns + 1, a * b),
            ];
            Some((points, self.cone * half_turn(longitude - self.central)))
        })
    }

    /// A field of the file's points as one of `grid`.
    pub fn resample(&self, values: &[Option<f32>], grid: Grid) -> Vec<Option<f32>> {
        self.around(grid)
            .map(|around| around.and_then(|(points, _)| between(values, points)))
            .collect()
    }

    /// The wind towards the east, or towards the north, from the components along the axes.
    pub fn turned(
        &self,
        along: &[Option<f32>],
        up: &[Option<f32>],
        grid: Grid,
        northward: bool,
    ) -> Vec<Option<f32>> {
        self.around(grid)
            .map(|around| {
                let (points, angle) = around?;
                let (u, v) = (between(along, points)?, between(up, points)?);
                // The sine and cosine are within 1, so the result is as large as the wind.
                #[allow(clippy::cast_possible_truncation)]
                let (sin, cos) = (angle.sin() as f32, angle.cos() as f32);
                Some(if northward {
                    cos * v - sin * u
                } else {
                    cos * u + sin * v
                })
            })
            .collect()
    }

    /// Tells one grid from another.
    pub fn hash_into(&self, hasher: &mut impl Hasher) {
        for number in [
            self.origin.0,
            self.origin.1,
            self.spacing.0,
            self.spacing.1,
            self.cone,
            self.central,
        ] {
            number.to_bits().hash(hasher);
        }
        (self.columns, self.rows, self.turns).hash(hasher);
    }
}

/// The value between four points; `None` if one that counts has none.
fn between(values: &[Option<f32>], points: [(usize, f64); 4]) -> Option<f32> {
    let mut sum = 0.0;
    for (at, weight) in points {
        if weight > 1e-6 {
            sum += f64::from((*values.get(at)?)?) * weight;
        }
    }
    #[allow(clippy::cast_possible_truncation)]
    Some(sum as f32)
}
