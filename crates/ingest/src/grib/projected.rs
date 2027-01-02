//! Grids on a plane projected from a sphere: Lambert conformal (GRIB2 template 3.30, SPEC-0224),
//! polar stereographic (3.20) and Mercator (3.10, SPEC-0341), and their resampling to a grid of
//! latitude and longitude.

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

/// The furthest from the equator a Mercator grid is read, in degrees: the pole is not on its plane.
const FURTHEST: f64 = 89.0;

/// What section 3 says of a projected grid, in degrees and metres.
#[derive(Debug, Clone, Copy)]
pub(super) struct Said {
    pub radius: f64,
    pub columns: usize,
    pub rows: usize,
    /// Latitude and longitude of the first point, the south western one.
    pub first: (f64, f64),
    /// Where the spacing is true.
    pub true_at: f64,
    pub spacing: (f64, f64),
    pub kind: Kind,
}

/// The projection a file names.
#[derive(Debug, Clone, Copy)]
pub(super) enum Kind {
    /// A cone: the longitude that points straight up on the plane, and the two parallels where it
    /// cuts the sphere.
    Lambert {
        central: f64,
        parallels: (f64, f64),
    },
    /// The plane at a pole: the longitude that points straight up (north) or down (south).
    Polar {
        central: f64,
        south: bool,
    },
    Mercator,
}

/// The plane and how places lie on it. Angles in radians, lengths in metres.
#[derive(Debug, Clone, Copy)]
enum Plane {
    /// `cone` is how much of a turn of longitude the cone takes, 1 at a pole, and `reach` the
    /// radius at the equator times the tangent that goes with it.
    Cone {
        cone: f64,
        reach: f64,
        central: f64,
        south: bool,
    },
    /// `scale` is the metres of the plane in a radian of longitude.
    Mercator { scale: f64, central: f64 },
}

/// A projected grid and how to find a place on it. The points go east, then north.
#[derive(Debug, Clone, Copy)]
pub(super) struct Projected {
    pub columns: usize,
    pub rows: usize,
    /// The first point on the plane and the spacing, in metres.
    origin: (f64, f64),
    spacing: (f64, f64),
    plane: Plane,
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

impl Plane {
    /// The plane a file names, or `None` for one that is not read.
    fn new(said: &Said) -> Option<Self> {
        match said.kind {
            Kind::Lambert { central, parallels } => {
                let parallels = [parallels.0, parallels.1];
                // The cone of the northern hemisphere, with the spacing true where it cuts the
                // sphere.
                let north = parallels.iter().all(|p| *p > 0.0 && *p < 89.0);
                let true_there = parallels.iter().any(|p| (p - said.true_at).abs() < 1e-6);
                if !(north && true_there && said.first.0.abs() < 89.0) {
                    return None;
                }
                let (one, two) = (parallels[0].to_radians(), parallels[1].to_radians());
                let cone = if (one - two).abs() < 1e-9 {
                    one.sin()
                } else {
                    (one.cos() / two.cos()).ln() / (tangent(two) / tangent(one)).ln()
                };
                let reach = said.radius * one.cos() * tangent(one).powf(cone) / cone;
                Some(Self::Cone {
                    cone,
                    reach,
                    central: central.to_radians(),
                    south: false,
                })
            }
            Kind::Polar { central, south } => {
                let sign = if south { -1.0 } else { 1.0 };
                let true_at = said.true_at * sign;
                // The other pole is infinitely far on the plane.
                let first = said.first.0 * sign;
                if !(true_at > 0.0 && true_at <= 90.0 && first > -60.0 && first <= 90.0) {
                    return None;
                }
                Some(Self::Cone {
                    cone: 1.0,
                    reach: said.radius * (1.0 + true_at.to_radians().sin()),
                    central: central.to_radians(),
                    south,
                })
            }
            Kind::Mercator => {
                if !(said.true_at.abs() < 80.0 && said.first.0.abs() < FURTHEST) {
                    return None;
                }
                let scale = said.radius * said.true_at.to_radians().cos();
                // The middle, so that no point of the grid is half a turn from it.
                #[allow(clippy::cast_precision_loss)]
                let width = (said.columns - 1) as f64 * said.spacing.0;
                Some(Self::Mercator {
                    scale,
                    central: half_turn(said.first.1.to_radians() + width / scale / 2.0),
                })
            }
        }
    }

    fn central(self) -> f64 {
        match self {
            Self::Cone { central, .. } | Self::Mercator { central, .. } => central,
        }
    }

    /// A place on the plane.
    fn project(self, latitude: f64, longitude: f64) -> (f64, f64) {
        match self {
            Self::Cone {
                cone,
                reach,
                central,
                south,
            } => {
                let sign = if south { -1.0 } else { 1.0 };
                let from_pole = reach / tangent(sign * latitude).powf(cone);
                let around = cone * half_turn(longitude - central);
                (from_pole * around.sin(), -sign * from_pole * around.cos())
            }
            Self::Mercator { scale, central } => (
                scale * half_turn(longitude - central),
                scale * tangent(latitude).ln(),
            ),
        }
    }

    /// The place of a point of the plane: latitude, and longitude from the central one.
    fn place(self, x: f64, y: f64) -> (f64, f64) {
        match self {
            Self::Cone {
                cone, reach, south, ..
            } => {
                let sign = if south { -1.0 } else { 1.0 };
                let tangent = (reach / x.hypot(y)).powf(1.0 / cone);
                let latitude = 2.0 * tangent.atan() - FRAC_PI_2;
                (sign * latitude, x.atan2(-sign * y) / cone)
            }
            Self::Mercator { scale, .. } => (2.0 * (y / scale).exp().atan() - FRAC_PI_2, x / scale),
        }
    }

    /// The angle from the plane's axes to true east and north at a longitude.
    fn turn(self, longitude: f64) -> f64 {
        match self {
            Self::Cone {
                cone,
                central,
                south,
                ..
            } => {
                let sign = if south { -1.0 } else { 1.0 };
                sign * cone * half_turn(longitude - central)
            }
            Self::Mercator { .. } => 0.0,
        }
    }
}

impl Projected {
    /// The grid, and the grid of latitude and longitude its fields are resampled to; `None` for a
    /// grid that is not read, or one of more than `most` points once resampled.
    pub fn new(said: Said, turns: bool, most: usize) -> Option<(Self, Grid)> {
        let spaced = SPACING.contains(&said.spacing.0) && SPACING.contains(&said.spacing.1);
        let sphere = (6.0e6..7.0e6).contains(&said.radius);
        if !(spaced && sphere && said.columns >= 2 && said.rows >= 2) {
            return None;
        }
        let plane = Plane::new(&said)?;
        let mut projected = Self {
            columns: said.columns,
            rows: said.rows,
            origin: (0.0, 0.0),
            spacing: said.spacing,
            plane,
            turns,
        };
        projected.origin = plane.project(said.first.0.to_radians(), said.first.1.to_radians());
        let points = projected.columns.saturating_mul(projected.rows);
        let warranted = points.saturating_mul(MOST_FOR_EACH) + MOST_BESIDE.min(most);
        let grid = projected.covering(said.radius, most.min(warranted))?;
        Some((projected, grid))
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
        let degree = radius * PI / 180.0;
        let step =
            ((self.spacing.0.min(self.spacing.1) / degree * 1_000.0).round() / 1_000.0).max(0.001);
        // A pole, where the plane has one, and on a polar plane the middle of the grid, from which
        // longitudes are counted so that none wraps.
        let (pole, from) = match self.plane {
            Plane::Cone { cone, south, .. } => {
                let holds = x0 <= 0.0 && x0 + width >= 0.0 && y0 <= 0.0 && y0 + height >= 0.0;
                let whole = cone >= 1.0;
                // A cone that does not reach round the pole has no west and east there.
                if holds && !whole {
                    return None;
                }
                let from = if whole {
                    self.plane.place(x0 + width / 2.0, y0 + height / 2.0).1
                } else {
                    0.0
                };
                (holds.then_some(if south { -1.0 } else { 1.0 }), from)
            }
            Plane::Mercator { .. } => (None, 0.0),
        };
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
            let (latitude, longitude) = self.plane.place(x, y);
            let latitude = latitude.to_degrees();
            let longitude = half_turn_near(longitude, from).to_degrees();
            (south, north) = (south.min(latitude), north.max(latitude));
            (west, east) = (west.min(longitude), east.max(longitude));
        }
        if let Plane::Mercator { .. } = self.plane
            && !(south > -FURTHEST && north < FURTHEST && width / degree / 360.0 < 1.0)
        {
            return None;
        }
        if let Some(pole) = pole {
            return round_pole(pole, if pole > 0.0 { south } else { -north }, step, most);
        }
        let central = half_turn(self.plane.central()).to_degrees();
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
            let (x, y) = self.plane.project(latitude, longitude);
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
            Some((points, self.plane.turn(longitude)))
        })
    }

    /// A field of the file's points as one of `grid`.
    pub fn resample(&self, values: &[Option<f32>], grid: Grid) -> Vec<Option<f32>> {
        self.around(grid)
            .map(|around| around.and_then(|(points, _)| between(values, points)))
            .collect()
    }

    /// A field of codes as one of `grid`: that of the file's nearest point.
    pub fn nearest(&self, values: &[Option<f32>], grid: Grid) -> Vec<Option<f32>> {
        self.around(grid)
            .map(|around| {
                let (points, _) = around?;
                let &(at, _) = points.iter().max_by(|a, b| a.1.total_cmp(&b.1))?;
                values.get(at).copied().flatten()
            })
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
        let (kind, numbers) = match self.plane {
            Plane::Cone {
                cone,
                central,
                south,
                ..
            } => (u8::from(south), [cone, central]),
            Plane::Mercator { scale, central } => (2, [scale, central]),
        };
        kind.hash(hasher);
        for number in [self.origin.0, self.origin.1, self.spacing.0, self.spacing.1]
            .into_iter()
            .chain(numbers)
        {
            number.to_bits().hash(hasher);
        }
        (self.columns, self.rows, self.turns).hash(hasher);
    }
}

/// An angle within half a turn of another.
fn half_turn_near(angle: f64, near: f64) -> f64 {
    near + half_turn(angle - near)
}

/// The grid of every longitude from `edge` degrees of latitude to a pole: 1 for the north, -1 for
/// the south, with `edge` counted towards that pole.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
fn round_pole(pole: f64, edge: f64, step: f64, most: usize) -> Option<Grid> {
    let rows = ((90.0 - edge) / step).ceil() + 1.0;
    // The spacing of the file at the edge; finer towards the pole.
    let columns = (360.0 * edge.to_radians().cos().max(0.05) / step).ceil();
    let points = rows * columns;
    if !(points >= 1.0 && points <= most as f64) {
        return None;
    }
    let far = 90.0 - (rows - 1.0) * step;
    Some(Grid {
        south: Angle::from_degrees(if pole > 0.0 { far } else { -90.0 }),
        west: Angle::from_degrees(-180.0),
        latitude_step: Angle::from_degrees(step),
        longitude_step: Angle::from_degrees(360.0 / columns),
        rows: rows as usize,
        columns: columns as usize,
    })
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
