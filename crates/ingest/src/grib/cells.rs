//! Unstructured grids (GRIB2 template 3.101): cells whose positions are fields of their own, and
//! their resampling to a grid of latitude and longitude (SPEC-0225).

use geodesy::Angle;

use super::Grid;

#[cfg(test)]
mod tests;

/// The most points of latitude and longitude taken for each cell, and beside those.
const MOST_FOR_EACH: usize = 8;
const MOST_BESIDE: usize = 10_000;
/// The most cells in one bin of the search: more are not the cells of a model.
const MOST_IN_BIN: usize = 64;
/// A point takes no value farther from every cell than this many spacings.
const REACH: f64 = 1.5;
/// No cell.
const NONE: u32 = u32::MAX;

/// What section 3 says of an unstructured grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Cells {
    pub count: usize,
    /// The name of the grid (a UUID).
    pub name: [u8; 16],
}

/// The cells of a grid placed, and the cells each point of a latitude and longitude grid takes.
#[derive(Debug)]
pub(super) struct Mesh {
    pub grid: Grid,
    /// For each point, the three nearest cells and their weights.
    points: Vec<[(u32, f32); 3]>,
}

/// Degrees brought into -180 up to 180.
fn half_turn(degrees: f64) -> f64 {
    (degrees + 180.0).rem_euclid(360.0) - 180.0
}

/// The square of the distance between two places near each other, in degrees of latitude.
fn square(a: (f64, f64), b: (f64, f64), narrowing: f64) -> f64 {
    let (up, along) = (a.0 - b.0, (a.1 - b.1) * narrowing);
    up * up + along * along
}

/// The cells sorted into squares of latitude and longitude.
struct Bins {
    south: f64,
    west: f64,
    side: f64,
    rows: usize,
    columns: usize,
    /// Where the cells of each bin start in `cells`.
    starts: Vec<usize>,
    cells: Vec<u32>,
}

impl Bins {
    // The counts are limited before they are cast.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn new(places: &[(f64, f64)], bounds: [f64; 4]) -> Option<Self> {
        let [south, north, west, east] = bounds;
        let side = ((north - south) * (east - west) / places.len() as f64).sqrt();
        if !(side.is_finite() && side > 1e-4) {
            return None;
        }
        let count = |span: f64| (span / side).floor() + 1.0;
        let (rows, columns) = (count(north - south), count(east - west));
        // A thin line of cells has many more bins than cells.
        if rows * columns > (places.len() * 4 + MOST_BESIDE) as f64 {
            return None;
        }
        let mut bins = Self {
            south,
            west,
            side,
            rows: rows as usize,
            columns: columns as usize,
            starts: vec![0; rows as usize * columns as usize + 1],
            cells: vec![0; places.len()],
        };
        for &place in places {
            let bin = bins.of(place);
            bins.starts[bin + 1] += 1;
        }
        if bins.starts.iter().any(|&held| held > MOST_IN_BIN) {
            return None;
        }
        for bin in 1..bins.starts.len() {
            bins.starts[bin] += bins.starts[bin - 1];
        }
        let mut next = bins.starts.clone();
        for (cell, &place) in places.iter().enumerate() {
            let bin = bins.of(place);
            bins.cells[next[bin]] = u32::try_from(cell).ok()?;
            next[bin] += 1;
        }
        Some(bins)
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn of(&self, place: (f64, f64)) -> usize {
        let row = (((place.0 - self.south) / self.side) as usize).min(self.rows - 1);
        let column = (((place.1 - self.west) / self.side) as usize).min(self.columns - 1);
        row * self.columns + column
    }

    /// The cells of the bins within `up` degrees of latitude and `along` of longitude of a place.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn near(&self, place: (f64, f64), up: f64, along: f64) -> impl Iterator<Item = u32> + '_ {
        let span = |at: f64, within: f64, count: usize| {
            let first = ((at - within) / self.side).floor().max(0.0) as usize;
            let after = ((at + within) / self.side).floor() + 1.0;
            first.min(count)..(after.max(0.0) as usize).min(count)
        };
        let rows = span(place.0 - self.south, up, self.rows);
        let columns = span(place.1 - self.west, along, self.columns);
        rows.flat_map(move |row| {
            let first = row * self.columns + columns.start;
            let after = row * self.columns + columns.end;
            self.cells[self.starts[first]..self.starts[after]]
                .iter()
                .copied()
        })
    }
}

/// How much shorter a degree of longitude is than one of latitude, and not near nothing.
fn narrowing(latitude: f64) -> f64 {
    latitude.to_radians().cos().max(0.05)
}

/// The middle one of the distances from some cells to their nearest neighbours.
fn spacing(places: &[(f64, f64)], bins: &Bins) -> Option<f64> {
    let apart = (places.len() / 100).max(1);
    let mut nearest: Vec<f64> = places
        .iter()
        .enumerate()
        .step_by(apart)
        .filter_map(|(cell, &place)| {
            let shorter = narrowing(place.0);
            let within = bins.side * 3.0;
            bins.near(place, within, within / shorter)
                .filter(|&other| other as usize != cell)
                .map(|other| square(place, places[other as usize], shorter))
                .min_by(f64::total_cmp)
        })
        .collect();
    nearest.sort_by(f64::total_cmp);
    nearest.get(nearest.len() / 2).map(|square| square.sqrt())
}

impl Mesh {
    /// The cells at these latitudes and longitudes in degrees; `None` for cells that are not read,
    /// or that would take more than `most` points.
    // The counts are checked against the limit before they are cast.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    pub fn new(latitudes: &[Option<f32>], longitudes: &[Option<f32>], most: usize) -> Option<Self> {
        if latitudes.len() < 3 || latitudes.len() != longitudes.len() {
            return None;
        }
        let first = half_turn(f64::from(longitudes.first().copied().flatten()?));
        // Longitudes are counted from the first cell's, so that nothing wraps.
        let places: Option<Vec<(f64, f64)>> = latitudes
            .iter()
            .zip(longitudes)
            .map(|(latitude, longitude)| {
                let (latitude, longitude) = (f64::from((*latitude)?), f64::from((*longitude)?));
                (latitude.abs() <= 90.0 && longitude.abs() <= 360.0)
                    .then(|| (latitude, first + half_turn(longitude - first)))
            })
            .collect();
        let places = places?;
        let mut bounds = [f64::MAX, f64::MIN, f64::MAX, f64::MIN];
        for &(latitude, longitude) in &places {
            bounds = [
                bounds[0].min(latitude),
                bounds[1].max(latitude),
                bounds[2].min(longitude),
                bounds[3].max(longitude),
            ];
        }
        let bins = Bins::new(&places, bounds)?;
        let spacing = spacing(&places, &bins)?;
        // Up to a degree, so that no row of the grid is past a pole.
        if !(0.001..=1.0).contains(&spacing) {
            return None;
        }
        let step = spacing.log2().round().exp2();
        let first_row = (bounds[0] / step).floor();
        let first_column = (bounds[2] / step).floor();
        let rows = (bounds[1] / step).ceil() - first_row + 1.0;
        let columns = (bounds[3] / step).ceil() - first_column + 1.0;
        let warranted = places.len() * MOST_FOR_EACH + MOST_BESIDE.min(most);
        if !(rows * columns <= most.min(warranted) as f64 && columns * step < 360.0) {
            return None;
        }
        let (rows, columns) = (rows as usize, columns as usize);
        let reach = spacing * REACH;
        let points = (0..rows * columns)
            .map(|at| {
                let place = (
                    (first_row + (at / columns) as f64) * step,
                    (first_column + (at % columns) as f64) * step,
                );
                stencil(&places, &bins, place, reach)
            })
            .collect();
        let mut west = first_column * step;
        if !(-180.0..180.0).contains(&west) {
            west = half_turn(west);
        }
        Some(Self {
            grid: Grid {
                south: Angle::from_degrees(first_row * step),
                west: Angle::from_degrees(west),
                latitude_step: Angle::from_degrees(step),
                longitude_step: Angle::from_degrees(step),
                rows,
                columns,
            },
            points,
        })
    }

    /// A field of codes as one of the grid: that of the nearest cell.
    pub fn nearest(&self, values: &[Option<f32>]) -> Vec<Option<f32>> {
        self.points
            .iter()
            // The first of a stencil weighs most.
            .map(|stencil| match stencil[0].0 {
                NONE => None,
                cell => values.get(cell as usize).copied().flatten(),
            })
            .collect()
    }

    /// A field of the cells as one of the grid; missing far from any cell or beside a missing one.
    pub fn resample(&self, values: &[Option<f32>]) -> Vec<Option<f32>> {
        self.points
            .iter()
            .map(|stencil| {
                if stencil[0].0 == NONE {
                    return None;
                }
                let mut sum = 0.0;
                for &(cell, weight) in stencil.iter().filter(|(cell, _)| *cell != NONE) {
                    sum += (*values.get(cell as usize)?)? * weight;
                }
                Some(sum)
            })
            .collect()
    }
}

/// The three nearest cells of a point, weighted by the inverse squares of their distances; none
/// where the nearest is beyond `reach`.
fn stencil(places: &[(f64, f64)], bins: &Bins, place: (f64, f64), reach: f64) -> [(u32, f32); 3] {
    let shorter = narrowing(place.0);
    let mut nearest = [(f64::MAX, NONE); 3];
    for cell in bins.near(place, reach * 2.0, reach * 2.0 / shorter) {
        let Some(&at) = places.get(cell as usize) else {
            continue;
        };
        let distance = square(place, at, shorter);
        if distance < nearest[2].0 {
            nearest[2] = (distance, cell);
            nearest.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
    }
    let mut stencil = [(NONE, 0.0); 3];
    if nearest[0].0 > reach * reach {
        return stencil;
    }
    let weight = |square: f64| 1.0 / square.max(1e-12);
    let taken = nearest
        .iter()
        .filter(|(distance, cell)| *cell != NONE && *distance <= 4.0 * reach * reach);
    let whole: f64 = taken.clone().map(|(distance, _)| weight(*distance)).sum();
    for (slot, &(distance, cell)) in stencil.iter_mut().zip(taken) {
        // A share of the whole, from 0 to 1.
        #[allow(clippy::cast_possible_truncation)]
        let share = (weight(distance) / whole) as f32;
        *slot = (cell, share);
    }
    stencil
}
