//! S-104 water level and S-111 surface current files (SPEC-0260).
//!
//! All input is untrusted. A file is refused or read; nothing panics.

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
#[derive(Debug)]
pub struct Dataset {
    product: Product,
    edition: &'static str,
    name: String,
    issued: Option<i64>,
    grid: Grid,
    times: Vec<i64>,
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
    pub fn open_with(_bytes: Vec<u8>, _limits: Limits) -> Result<Self, Refusal> {
        Err(Refusal::Malformed)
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
    pub fn values(&self, _index: usize) -> Result<Values, Refusal> {
        Err(Refusal::Malformed)
    }
}
