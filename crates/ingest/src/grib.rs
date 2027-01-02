//! Forecast fields from GRIB2 files (SPEC-0219) and GRIB1 files (SPEC-0288).
//!
//! All input is untrusted. A file is refused as a whole or read; nothing panics.

use std::collections::HashMap;
use std::sync::Arc;

use geodesy::{Angle, Position};

mod cells;
mod decode;
mod edition1;
mod message;
mod projected;
#[cfg(test)]
mod tests;

use decode::Packed;

/// The largest number of points one field may hold: a global 0.1° grid has 6,483,600.
pub const MAX_POINTS: usize = 6_500_000;
/// The largest file that is read, in bytes.
pub const MAX_FILE_BYTES: usize = 1 << 30;

/// Limits on what is read. The default is what SPEC-0219 states.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The size of a file, in bytes.
    pub file_bytes: usize,
    /// The number of points of one field.
    pub points: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            file_bytes: MAX_FILE_BYTES,
            points: MAX_POINTS,
        }
    }
}

/// Why a whole file is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The bytes are not a GRIB file.
    NotGrib,
    /// The file ends early.
    Truncated,
    /// A length in the file does not fit what holds it, or a message does not end where it says.
    BadLength,
    /// A field has more points than the limit, or another number than its grid.
    BadPointCount,
    /// The file is larger than the limit.
    TooLarge,
    /// A field's content cannot be read.
    Malformed,
}

/// Why one field is not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    /// A quantity the engine does not read.
    Quantity,
    /// A quantity it reads, at another level.
    Level,
    /// A grid that is not read, or cells whose positions the file does not hold.
    Grid,
    /// A product or a packing that is not read.
    Product,
    /// One wind component without the other for the same grid and time.
    LoneWindComponent,
}

/// What a field's values are. SI units; directions in radians.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quantity {
    /// Wind towards the east at 10 m, m/s.
    WindEastward,
    /// Wind towards the north at 10 m, m/s.
    WindNorthward,
    /// Wind gust, m/s.
    Gust,
    /// Pressure at mean sea level, Pa.
    Pressure,
    /// The part of the sky that cloud covers, 0 to 1 (SPEC-0305).
    CloudCover,
    /// The same of low cloud alone (SPEC-0355).
    LowCloud,
    /// The same of middle cloud alone.
    MiddleCloud,
    /// The same of high cloud alone.
    HighCloud,
    /// How far one can see, m.
    Visibility,
    /// What falls, as the place of its type in `engine_api::PrecipitationType::ALL`.
    PrecipitationType,
    /// 1 where rain falls, else 0.
    RainFlag,
    /// 1 where rain freezes, else 0.
    FreezingRainFlag,
    /// 1 where ice pellets fall, else 0.
    IcePelletsFlag,
    /// 1 where snow falls, else 0.
    SnowFlag,
    /// Rain, snow and hail together as liquid water, kg/m²/s.
    PrecipitationRate,
    /// The same accumulated over the field's interval, kg/m².
    Precipitation,
    /// Significant height of wind waves and swell together, m.
    WaveHeight,
    /// Direction the primary waves come from, radians.
    PrimaryWaveDirection,
    /// Mean direction the waves come from, radians.
    MeanWaveDirection,
    /// Primary wave mean period, s.
    PrimaryWavePeriod,
    /// Mean wave period, s.
    MeanWavePeriod,
    /// Peak wave period, s.
    PeakWavePeriod,
}

/// What a value over an interval says of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Statistic {
    /// The mean over the interval.
    Average,
    /// The largest value in it, as for a gust.
    Maximum,
    /// The smallest value in it.
    Minimum,
    /// The sum over the interval, as for a total of rain.
    Accumulation,
}

/// Which run of which model a field is from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Identity {
    /// Originating centre (GRIB2 common code table C-11).
    pub centre: u16,
    /// The centre's number for the model or generating process.
    pub process: u8,
    /// The run's reference time, seconds since 1970-01-01 UTC.
    pub run: i64,
    /// Ensemble member; `None` for a forecast that is not of an ensemble.
    pub member: Option<u8>,
}

/// A regular latitude and longitude grid. Whatever order the file has, rows go from south to north
/// and each row from west to east.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grid {
    /// Latitude of the southern row.
    pub south: Angle,
    /// Longitude of the western column, from -180° up to 180°.
    pub west: Angle,
    /// From one row to the next.
    pub latitude_step: Angle,
    /// From one column to the next, eastward.
    pub longitude_step: Angle,
    /// Rows.
    pub rows: usize,
    /// Columns.
    pub columns: usize,
}

impl Grid {
    /// The position of a point, or `None` outside the grid.
    #[must_use]
    pub fn position(&self, row: usize, column: usize) -> Option<Position> {
        if row >= self.rows || column >= self.columns {
            return None;
        }
        // Grids have far fewer than 2^52 rows or columns, so the casts are exact.
        #[allow(clippy::cast_precision_loss)]
        let (row, column) = (row as f64, column as f64);
        let latitude = self.south.degrees() + row * self.latitude_step.degrees();
        let longitude = self.west.degrees() + column * self.longitude_step.degrees();
        // The position type brings the longitude into its range.
        Position::from_degrees(latitude, longitude).ok()
    }
}

/// One quantity on one grid at one time.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// Which run of which model.
    pub identity: Identity,
    /// What the values are.
    pub quantity: Quantity,
    /// The valid time, seconds since 1970-01-01 UTC; for an interval, its end.
    pub valid: i64,
    /// The start of the interval the value covers; `None` for a value at one time.
    pub interval_start: Option<i64>,
    /// What the value says of its interval; `None` for a value at one time.
    pub statistic: Option<Statistic>,
    /// Where the values are.
    pub grid: Grid,
    /// `rows * columns` values, row by row; `None` where the file has no value.
    pub values: Vec<Option<f32>>,
}

/// What the start of a message says, for one who reads a file message by message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Heading {
    /// The bytes of the whole message.
    pub length: u64,
    /// The run's reference time, seconds since 1970-01-01 UTC.
    pub run: i64,
    /// The valid time of the field, or the end of its interval; the run's for a field that is not
    /// read.
    pub valid: i64,
    /// What the field is; `None` for one that is not read.
    pub quantity: Option<Quantity>,
}

/// Reads the start of a message, up to where it says what its field is.
///
/// # Errors
///
/// When the bytes are not such a start, or end before it says.
pub fn heading(start: &[u8]) -> Result<Heading, Refusal> {
    message::heading(start)
}

/// A file whose framing was checked. Its fields are decoded one at a time.
#[derive(Debug)]
pub struct Forecast<'a> {
    fields: Vec<Packed<'a>>,
    skipped: Vec<(Skip, usize)>,
}

impl Forecast<'_> {
    /// How many fields are not read, by reason. A reason appears once, and only if above zero.
    #[must_use]
    pub fn skipped(&self) -> &[(Skip, usize)] {
        &self.skipped
    }

    /// The fields, decoded one at a time, in the order of the file.
    ///
    /// A field whose data cannot be decoded gives an error. The file is then refused: keep nothing
    /// of it, also not the fields decoded before.
    pub fn fields(&self) -> impl Iterator<Item = Result<Field, Refusal>> + '_ {
        self.fields.iter().map(Packed::decode)
    }
}

/// The most unstructured grids placed in one file: a model's file has one, and each one costs time
/// and memory far beyond its size in the file.
const MOST_MESHES: usize = 4;

/// Gives the fields of each unstructured grid the places of its cells, from the fields of their
/// latitudes and longitudes; drops those of a grid without.
fn place(
    fields: &mut Vec<Packed<'_>>,
    positions: &[(bool, Packed<'_>)],
    limits: Limits,
) -> Result<(), Refusal> {
    let mut meshes: Vec<(cells::Cells, Option<Arc<cells::Mesh>>)> = Vec::new();
    for field in fields.iter_mut() {
        let Some(of) = field.raster.cells else {
            continue;
        };
        let mesh = if let Some((_, mesh)) = meshes.iter().find(|(known, _)| *known == of) {
            mesh.clone()
        } else if meshes.len() == MOST_MESHES {
            None
        } else {
            let values = |latitude: bool| {
                positions
                    .iter()
                    .find(|(is, field)| *is == latitude && field.raster.cells == Some(of))
                    .map(|(_, field)| field.file_values())
                    .transpose()
            };
            let mesh = match (values(true)?, values(false)?) {
                (Some(latitudes), Some(longitudes)) => {
                    cells::Mesh::new(&latitudes, &longitudes, limits.points).map(Arc::new)
                }
                _ => None,
            };
            meshes.push((of, mesh.clone()));
            mesh
        };
        if let Some(mesh) = &mesh {
            field.raster.grid = mesh.grid;
        }
        field.mesh = mesh;
    }
    fields.retain(|field| field.raster.cells.is_none() || field.mesh.is_some());
    Ok(())
}

/// Checks a file and finds its fields, with the limits of SPEC-0219.
///
/// # Errors
///
/// Why the whole file is refused.
pub fn read(bytes: &[u8]) -> Result<Forecast<'_>, Refusal> {
    read_with(bytes, Limits::default())
}

/// [`read`] with other limits.
///
/// # Errors
///
/// Why the whole file is refused.
pub fn read_with(bytes: &[u8], limits: Limits) -> Result<Forecast<'_>, Refusal> {
    if bytes.len() > limits.file_bytes {
        return Err(Refusal::TooLarge);
    }
    let message::Contents {
        mut fields,
        positions,
        mut skipped,
    } = message::walk(bytes, limits)?;
    let before = fields.len();
    place(&mut fields, &positions, limits)?;
    skipped.add(Skip::Grid, before - fields.len());
    // A wind component is only returned with the other one of its run, time and grid.
    let components: HashMap<_, _> = fields
        .iter()
        .filter_map(|field| Some((field.wind_key()?, field.clone())))
        .collect();
    let before = fields.len();
    fields.retain_mut(|field| {
        let Some(mut key) = field.wind_key() else {
            return true;
        };
        key.northward = !key.northward;
        let other = components.get(&key);
        // Along the axes of a grid, each component needs the other to be turned.
        if field
            .raster
            .projected
            .is_some_and(|projected| projected.turns)
        {
            field.partner = other.cloned().map(Box::new);
        }
        other.is_some()
    });
    skipped.add(Skip::LoneWindComponent, before - fields.len());
    Ok(Forecast {
        fields,
        skipped: skipped.into_counts(),
    })
}
