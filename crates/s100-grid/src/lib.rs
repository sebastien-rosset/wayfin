//! S-104 water level and S-111 surface current files (SPEC-0260).
//!
//! All input is untrusted. A file is refused or read; nothing panics.

use std::collections::HashSet;
use std::fmt;

use hdf5_reader::group::Group;
use hdf5_reader::{Datatype, Hdf5File, OpenOptions};

mod attributes;
mod time;

use attributes::{integer, number, text};

/// The eight bytes an HDF5 file starts with.
const SIGNATURE: &[u8] = b"\x89HDF\r\n\x1a\n";
/// Metres a second in a knot.
const KNOT: f64 = 1852.0 / 3600.0;
/// What a file holds where it has no value.
const NO_VALUE: f64 = -9999.0;
/// Deeper than the sea, metres.
const DEEPEST: f64 = 11_000.0;
/// More than a record of any product here takes.
const RECORD_BYTES: usize = 16;

/// Limits on what is read. The default is what SPEC-0260 states.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The size of a file, in bytes.
    pub file_bytes: usize,
    /// The number of points of one time step.
    pub points: usize,
    /// The number of time steps.
    pub times: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            file_bytes: 256 << 20,
            points: 6_500_000,
            times: 1_000,
        }
    }
}

/// Why a file, or one of its time steps, is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The bytes are not an HDF5 file.
    NotHdf5,
    /// Something the file has to hold is missing or cannot be read.
    Malformed,
    /// Neither S-104 nor S-111.
    Product,
    /// An edition that is not read.
    Edition,
    /// Another data coding format than a regular grid, or another order of its points.
    Coding,
    /// Other horizontal or vertical coordinates.
    Coordinates,
    /// More than one feature instance.
    Instances,
    /// A time step that does not fit the grid, or a count of steps other than declared.
    Shape,
    /// Times that cannot be read or do not increase.
    Times,
    /// A value outside what the product allows.
    Value,
    /// Points of a time step that the file never wrote.
    Unwritten,
    /// Over a limit.
    TooLarge,
}

/// What the current's depth is measured as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DepthKind {
    /// The average of a layer.
    LayerAverage,
    /// Below the sea surface.
    BelowSurface,
    /// Below the vertical datum.
    BelowDatum,
    /// Above the sea bottom.
    AboveBottom,
}

/// The product, and what qualifies its values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Product {
    /// S-111.
    SurfaceCurrent {
        /// Metres, never negative.
        depth: f32,
        /// What the depth is measured as.
        kind: DepthKind,
    },
    /// S-104.
    WaterLevel {
        /// The S-100 code of the vertical datum, or the EPSG code when `epsg`.
        datum: u16,
        /// The code is EPSG's.
        epsg: bool,
    },
}

/// A regular grid of points in degrees on WGS 84, rows from south to north, each from west to east.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grid {
    /// Latitude of the southern row.
    pub south: f64,
    /// Longitude of the western column.
    pub west: f64,
    /// From one row to the next.
    pub latitude_step: f64,
    /// From one column to the next, eastward.
    pub longitude_step: f64,
    /// Rows.
    pub rows: usize,
    /// Columns.
    pub columns: usize,
}

/// A current: the velocity the water flows with, m/s.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Current {
    /// Towards the east.
    pub east: f32,
    /// Towards the north.
    pub north: f32,
}

/// The values of one time step, row by row; `None` where there is none.
#[derive(Debug, Clone, PartialEq)]
pub enum Values {
    /// S-111.
    Currents(Vec<Option<Current>>),
    /// S-104: metres above the vertical datum.
    Heights(Vec<Option<f32>>),
}

/// One file, opened and checked. Times are seconds since 1970-01-01 UTC.
pub struct Dataset {
    product: Product,
    edition: &'static str,
    name: String,
    issued: Option<i64>,
    grid: Grid,
    times: Vec<i64>,
    steps: Vec<hdf5_reader::Dataset>,
}

impl fmt::Debug for Dataset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Dataset")
            .field("product", &self.product)
            .field("edition", &self.edition)
            .field("name", &self.name)
            .field("grid", &self.grid)
            .field("times", &self.times.len())
            .finish_non_exhaustive()
    }
}

/// The two products, before their own attributes are read.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Current,
    Level,
}

impl Kind {
    fn feature(self) -> &'static str {
        match self {
            Kind::Current => "SurfaceCurrent",
            Kind::Level => "WaterLevel",
        }
    }
}

fn product_edition(specification: &str) -> Result<(Kind, &'static str), Refusal> {
    match specification {
        "INT.IHO.S-111.1.0" => Ok((Kind::Current, "1.0")),
        "INT.IHO.S-111.2.0" => Ok((Kind::Current, "2.0")),
        "INT.IHO.S-104.2.0" => Ok((Kind::Level, "2.0")),
        other if other.starts_with("INT.IHO.S-111.") || other.starts_with("INT.IHO.S-104.") => {
            Err(Refusal::Edition)
        }
        _ => Err(Refusal::Product),
    }
}

/// The coordinates the values are placed in: WGS 84, and heights that are up.
fn check_coordinates(root: &Group, kind: Kind) -> Result<(), Refusal> {
    // S-111 1.0 names the datum; later editions and S-104 name the reference system.
    let horizontal =
        integer(root, "horizontalCRS").or_else(|_| integer(root, "horizontalDatumValue"))?;
    if horizontal != 4326 {
        return Err(Refusal::Coordinates);
    }
    if kind == Kind::Level && integer(root, "verticalCS")? != 6499 {
        return Err(Refusal::Coordinates);
    }
    Ok(())
}

fn check_coding(container: &Group) -> Result<(), Refusal> {
    if integer(container, "dataCodingFormat")? != 2 {
        return Err(Refusal::Coding);
    }
    let order = text(container, "sequencingRule.scanDirection")?;
    if !order
        .replace(' ', "")
        .eq_ignore_ascii_case("longitude,latitude")
    {
        return Err(Refusal::Coding);
    }
    Ok(())
}

fn read_grid(instance: &Group, limits: Limits) -> Result<Grid, Refusal> {
    if text(instance, "startSequence").is_ok_and(|start| start.replace(' ', "") != "0,0") {
        return Err(Refusal::Coding);
    }
    let count = |name| {
        usize::try_from(integer(instance, name)?)
            .ok()
            .filter(|n| *n > 0)
            .ok_or(Refusal::Shape)
    };
    let rows = count("numPointsLatitudinal")?;
    let columns = count("numPointsLongitudinal")?;
    if rows.checked_mul(columns).is_none_or(|n| n > limits.points) {
        return Err(Refusal::TooLarge);
    }
    let grid = Grid {
        south: number(instance, "gridOriginLatitude")?,
        west: number(instance, "gridOriginLongitude")?,
        latitude_step: number(instance, "gridSpacingLatitudinal")?,
        longitude_step: number(instance, "gridSpacingLongitudinal")?,
        rows,
        columns,
    };
    if !(grid.latitude_step > 0.0 && grid.longitude_step > 0.0) {
        return Err(Refusal::Coding);
    }
    // Points stay on the globe.
    #[allow(clippy::cast_precision_loss)]
    let (north, width) = (
        grid.south + grid.latitude_step * (rows - 1) as f64,
        grid.longitude_step * (columns - 1) as f64,
    );
    let on_globe = grid.south >= -90.0
        && north <= 90.0
        && (-180.0..=180.0).contains(&grid.west)
        // No further than once round.
        && width <= 360.0;
    if !on_globe {
        return Err(Refusal::Coordinates);
    }
    Ok(grid)
}

/// The time and the values of each step, in order, each of the grid's shape.
fn read_steps(
    instance: &Group,
    grid: Grid,
    limits: Limits,
) -> Result<(Vec<i64>, Vec<hdf5_reader::Dataset>), Refusal> {
    let declared = integer(instance, "numGRP")?;
    let mut groups: Vec<(u32, Group)> = instance
        .groups()
        .map_err(|_| Refusal::Malformed)?
        .into_iter()
        .filter_map(|group| {
            let number = group.name().strip_prefix("Group_")?.parse().ok()?;
            Some((number, group))
        })
        .collect();
    if groups.len() > limits.times || usize::try_from(declared).is_ok_and(|n| n > limits.times) {
        return Err(Refusal::TooLarge);
    }
    if groups.is_empty() || usize::try_from(declared) != Ok(groups.len()) {
        return Err(Refusal::Shape);
    }
    groups.sort_by_key(|(number, _)| *number);
    let shape = [grid.rows as u64, grid.columns as u64];
    let mut times = Vec::with_capacity(groups.len());
    let mut steps = Vec::with_capacity(groups.len());
    for (_, group) in groups {
        let time = text(&group, "timePoint")
            .ok()
            .and_then(|t| time::point(&t))
            .ok_or(Refusal::Times)?;
        if times.last().is_some_and(|last| *last >= time) {
            return Err(Refusal::Times);
        }
        let values = group.dataset("values").map_err(|_| Refusal::Malformed)?;
        if values.shape() != shape {
            return Err(Refusal::Shape);
        }
        times.push(time);
        steps.push(values);
    }
    Ok((times, steps))
}

fn read_product(root: &Group, instance: &Group, kind: Kind) -> Result<Product, Refusal> {
    match kind {
        Kind::Current => {
            // Publishers write a depth below the surface with either sign.
            let written = number(root, "surfaceCurrentDepth")?;
            #[allow(clippy::float_cmp)]
            if written == NO_VALUE || written.abs() > DEEPEST {
                return Err(Refusal::Value);
            }
            #[allow(clippy::cast_possible_truncation)]
            let depth = written.abs() as f32;
            let kind = match integer(root, "depthTypeIndex")? {
                1 => DepthKind::LayerAverage,
                2 => DepthKind::BelowSurface,
                3 => DepthKind::BelowDatum,
                4 => DepthKind::AboveBottom,
                _ => return Err(Refusal::Malformed),
            };
            Ok(Product::SurfaceCurrent { depth, kind })
        }
        Kind::Level => {
            // An instance may have a datum of its own, with or without its own code list.
            let of = |name| {
                let own = instance.attribute(name).is_ok();
                integer(if own { instance } else { root }, name)
            };
            let datum = u16::try_from(of("verticalDatum")?).map_err(|_| Refusal::Coordinates)?;
            let epsg = match of("verticalDatumReference")? {
                1 => false,
                2 => true,
                _ => return Err(Refusal::Coordinates),
            };
            Ok(Product::WaterLevel { datum, epsg })
        }
    }
}

/// Where a member of a compound record is, and whether it is a number this crate reads.
fn member(record: &Datatype, name: &str) -> Result<(usize, Datatype), Refusal> {
    let Datatype::Compound { fields, .. } = record else {
        return Err(Refusal::Malformed);
    };
    fields
        .iter()
        .find(|f| f.name == name)
        .map(|f| (f.byte_offset as usize, f.datatype.clone()))
        .ok_or(Refusal::Malformed)
}

/// A floating point number of a record, which is already in the machine's byte order.
fn float(record: &[u8], (offset, datatype): &(usize, Datatype)) -> Result<f64, Refusal> {
    let Datatype::FloatingPoint { size, .. } = datatype else {
        return Err(Refusal::Malformed);
    };
    let bytes = record.get(*offset..).ok_or(Refusal::Malformed)?;
    match size {
        4 => bytes
            .first_chunk()
            .map(|b| f64::from(f32::from_ne_bytes(*b))),
        8 => bytes.first_chunk().map(|b| f64::from_ne_bytes(*b)),
        _ => None,
    }
    .ok_or(Refusal::Malformed)
}

/// HDF5 reads what was never written as the dataset's fill value, zero in the files seen, which
/// would pass for slack water. A chunked step must hold every chunk, and no step may be zero
/// bytes throughout, which is what one that was never allocated reads as.
fn check_written(
    step: &hdf5_reader::Dataset,
    shape: [usize; 2],
    bytes: &[u8],
) -> Result<(), Refusal> {
    if bytes.iter().all(|b| *b == 0) {
        return Err(Refusal::Unwritten);
    }
    let Some(chunk) = step.chunks() else {
        return Ok(());
    };
    let &[rows, columns] = chunk.as_slice() else {
        return Err(Refusal::Malformed);
    };
    if rows == 0 || columns == 0 {
        return Err(Refusal::Malformed);
    }
    let expected = shape[0].div_ceil(rows as usize) * shape[1].div_ceil(columns as usize);
    let mut written = HashSet::new();
    for chunk in step.iter_chunks().map_err(|_| Refusal::Malformed)? {
        let chunk = chunk.map_err(|_| Refusal::Malformed)?;
        written.insert(chunk.offsets().to_vec());
    }
    if written.len() < expected {
        return Err(Refusal::Unwritten);
    }
    Ok(())
}

/// `None` where the file has no value; an error for one the product does not allow.
fn within(value: f64, lowest: f64, highest: f64) -> Result<Option<f64>, Refusal> {
    #[allow(clippy::float_cmp)]
    if !value.is_finite() || value == NO_VALUE {
        Ok(None)
    } else if (lowest..=highest).contains(&value) {
        Ok(Some(value))
    } else {
        Err(Refusal::Value)
    }
}

impl Dataset {
    /// Opens a file and checks all but the values themselves.
    ///
    /// # Errors
    /// Why the file is refused.
    pub fn open(bytes: Vec<u8>) -> Result<Self, Refusal> {
        Self::open_with(bytes, Limits::default())
    }

    /// [`Self::open`] with other limits.
    ///
    /// # Errors
    /// Why the file is refused.
    pub fn open_with(bytes: Vec<u8>, limits: Limits) -> Result<Self, Refusal> {
        if bytes.len() > limits.file_bytes {
            return Err(Refusal::TooLarge);
        }
        if !bytes.starts_with(SIGNATURE) {
            return Err(Refusal::NotHdf5);
        }
        let largest = limits.points.saturating_mul(RECORD_BYTES);
        let options = OpenOptions::default()
            .with_max_read_bytes(largest)
            .with_max_chunk_bytes(largest);
        let file =
            Hdf5File::from_vec_with_options(bytes, options).map_err(|_| Refusal::Malformed)?;
        let root = file.root_group().map_err(|_| Refusal::Malformed)?;
        let specification = text(&root, "productSpecification").map_err(|_| Refusal::Product)?;
        let (kind, edition) = product_edition(&specification)?;
        check_coordinates(&root, kind)?;

        let feature = kind.feature();
        let container = root.group(feature).map_err(|_| Refusal::Malformed)?;
        check_coding(&container)?;
        let mut instances = container
            .groups()
            .map_err(|_| Refusal::Malformed)?
            .into_iter()
            .filter(|g| {
                g.name()
                    .strip_prefix(feature)
                    .is_some_and(|n| n.starts_with('.'))
            });
        let instance = instances.next().ok_or(Refusal::Malformed)?;
        if instances.next().is_some() {
            return Err(Refusal::Instances);
        }

        let grid = read_grid(&instance, limits)?;
        let (times, steps) = read_steps(&instance, grid, limits)?;
        let issued = text(&root, "issueDate").ok().and_then(|date| {
            let time = text(&root, "issueTime").unwrap_or_default();
            time::issued(&date, &time)
        });
        Ok(Self {
            product: read_product(&root, &instance, kind)?,
            edition,
            name: text(&root, "geographicIdentifier").unwrap_or_default(),
            issued,
            grid,
            times,
            steps,
        })
    }
    /// The product.
    #[must_use]
    pub fn product(&self) -> Product {
        self.product
    }

    /// The edition of the product specification, such as `2.0`.
    #[must_use]
    pub fn edition(&self) -> &str {
        self.edition
    }

    /// The area's name, as the file gives it.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// When the file was issued, if it says.
    #[must_use]
    pub fn issued(&self) -> Option<i64> {
        self.issued
    }

    /// The grid.
    #[must_use]
    pub fn grid(&self) -> Grid {
        self.grid
    }

    /// The time of each step, increasing.
    #[must_use]
    pub fn times(&self) -> &[i64] {
        &self.times
    }

    /// The values of the step at `index` of [`Self::times`].
    ///
    /// # Errors
    /// Why the step cannot be read; `Shape` when there is no such step.
    pub fn values(&self, index: usize) -> Result<Values, Refusal> {
        let step = self.steps.get(index).ok_or(Refusal::Shape)?;
        let datatype = step.dtype();
        let Datatype::Compound { size, .. } = datatype else {
            return Err(Refusal::Malformed);
        };
        let size = *size as usize;
        if size == 0 || size > RECORD_BYTES {
            return Err(Refusal::Malformed);
        }
        let bytes = step.read_native_bytes().map_err(|_| Refusal::Malformed)?;
        if Some(bytes.len()) != (self.grid.rows * self.grid.columns).checked_mul(size) {
            return Err(Refusal::Malformed);
        }
        check_written(step, [self.grid.rows, self.grid.columns], &bytes)?;
        let records = bytes.chunks_exact(size);
        match self.product {
            Product::SurfaceCurrent { .. } => {
                let speed = member(datatype, "surfaceCurrentSpeed")?;
                let direction = member(datatype, "surfaceCurrentDirection")?;
                records
                    .map(|record| {
                        let knots = within(float(record, &speed)?, 0.0, 99.0)?;
                        let degrees = within(float(record, &direction)?, 0.0, 360.0)?;
                        Ok(knots.zip(degrees).map(|(knots, degrees)| {
                            let (east, north) = degrees.to_radians().sin_cos();
                            #[allow(clippy::cast_possible_truncation)]
                            let part = |of: f64| (knots * KNOT * of) as f32;
                            Current {
                                east: part(east),
                                north: part(north),
                            }
                        }))
                    })
                    .collect::<Result<_, _>>()
                    .map(Values::Currents)
            }
            Product::WaterLevel { .. } => {
                let height = member(datatype, "waterLevelHeight")?;
                records
                    .map(|record| {
                        // Compared as the file's own kind of number, which 99.99 is not exactly.
                        let metres = within(float(record, &height)?, -99.991, 99.991)?;
                        #[allow(clippy::cast_possible_truncation)]
                        Ok(metres.map(|m| m as f32))
                    })
                    .collect::<Result<_, _>>()
                    .map(Values::Heights)
            }
        }
    }
}
