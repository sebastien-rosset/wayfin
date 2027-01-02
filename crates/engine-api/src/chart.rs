//! Charted features and depth, as a client reads them (SPEC-0191), and the parts of a chart they are
//! made of (SPEC-0185). SI units, WGS84.

use crate::{TimeRefused, When};
use std::fmt;
use std::path::Path;

use geodesy::{Angle, Distance, Position};

use crate::ChartCatalogue;
use crate::{
    Area, BoatDimensions, CheckPoint, CheckedRoute, CheckedSimplifyError, Route, RouteAnswer,
    RouteTiming, RoutingProblem, Saved, Simplified, Simplify, Stop,
};

/// The most features that one query of an area gives.
pub const MAX_CHART_FEATURES: usize = 50_000;

/// The farthest from a position that a depth query looks.
pub const MAX_DEPTH_RADIUS_METRES: f64 = 10_000.0;

/// The chart store of a data directory, read.
pub trait ChartRead {
    /// The text or picture file that the features of the cell call `name`, the value of their
    /// TXTDSC, NTXTDS or PICREP attribute, byte for byte; none if the store has no such file
    /// (SPEC-0200).
    ///
    /// # Errors
    ///
    /// The store cannot be read.
    fn chart_file(&self, cell: &str, name: &str) -> Result<Option<Vec<u8>>, ChartQueryError>;

    /// Every installed cell, in the order of names (SPEC-0198).
    ///
    /// # Errors
    ///
    /// The store cannot be read.
    fn installed(&self) -> Result<Vec<ChartCell>, ChartQueryError>;

    /// NOAA's catalogue as it is held, with whether each cell is installed: every cell in force,
    /// or those whose coverage meets the area. None while no catalogue is held (SPEC-0285).
    ///
    /// # Errors
    ///
    /// The area is not one, or the catalogue or the chart store cannot be read.
    fn catalogue(&self, area: Option<&Area>) -> Result<Option<ChartCatalogue>, ChartQueryError>;

    /// The raster charts, in the order of their numbers (SPEC-0237).
    ///
    /// # Errors
    ///
    /// The store cannot be used.
    fn rasters(&self) -> Result<Vec<RasterChart>, ChartQueryError>;

    /// The picture of one tile of a raster chart, or none where it has none: WebP, or from an
    /// MBTiles file PNG, JPEG or WebP.
    ///
    /// # Errors
    ///
    /// The store cannot be used.
    fn raster_tile(
        &self,
        number: &str,
        zoom: u8,
        x: u32,
        y: u32,
    ) -> Result<Option<Vec<u8>>, ChartQueryError>;

    /// Every feature of those classes (or of any) with a piece whose box meets the area, in the
    /// order of cell name and place.
    ///
    /// # Errors
    ///
    /// The area is not one, there are more than [`MAX_CHART_FEATURES`], or the store cannot be read.
    fn features(
        &self,
        area: &Area,
        classes: Option<&[ChartClass]>,
    ) -> Result<ChartFeatures, ChartQueryError>;

    /// How deep the charts say it is within `within` of the position.
    ///
    /// The distance is what things are looked for in. Coverage, and that there is a depth area, are
    /// judged at the position only: the answer does not say that all within the distance is charted.
    ///
    /// # Errors
    ///
    /// The distance is not from 0 to [`MAX_DEPTH_RADIUS_METRES`], or the store cannot be read.
    fn depth(&self, position: Position, within: Distance) -> Result<DepthAnswer, ChartQueryError>;

    /// Finds a route for the problem that keeps the margins of its profile from everything the
    /// chart shows (SPEC-0199).
    ///
    /// # Errors
    ///
    /// The boat or the timing is not allowed, the profile cannot be used, or the store cannot be
    /// read.
    fn plan_route(
        &self,
        problem: &RoutingProblem,
        stop: &Stop,
    ) -> Result<RouteAnswer, ChartQueryError>;

    /// Checks a line of points against the chart for a boat, with the margins of a routing profile
    /// (SPEC-0193, SPEC-0194). No profile means Standard. The timing says which legs keep the
    /// night margins (SPEC-0197).
    ///
    /// # Errors
    ///
    /// The line, the boat or the timing is not allowed, the profile cannot be used, or the store cannot be read.
    fn check_route(
        &self,
        points: &[CheckPoint],
        boat: Option<&BoatDimensions>,
        profile: Option<&str>,
        timing: &RouteTiming<When>,
    ) -> Result<CheckedRoute, ChartQueryError>;

    /// A saved route with fewer points, as [`crate::LibraryRead::simplified_route`] gives it,
    /// with no new leg that the check of this boat and profile blocks or that takes on something
    /// of the rules anew (SPEC-0175). The night margins count. Nothing is saved.
    ///
    /// # Errors
    ///
    /// As the library says of the request, as [`ChartRead::check_route`] says of the check, and
    /// [`ChartQueryError::Stopped`] once `stop` is called.
    fn simplify_checked(
        &self,
        saved: &Saved<Route>,
        request: &Simplify,
        boat: Option<&BoatDimensions>,
        profile: Option<&str>,
        stop: &Stop,
    ) -> Result<Simplified, CheckedSimplifyError>;
}

/// A raster chart: a picture that is drawn, and that no route check or router reads (SPEC-0237).
#[derive(Debug, Clone, PartialEq)]
pub struct RasterChart {
    /// The producer's number, by which it is replaced and removed.
    pub number: String,
    /// The chart's title.
    pub name: String,
    /// The scale's denominator, when the chart says it.
    pub scale: Option<u32>,
    /// What its picture lies within.
    pub bounds: Area,
    /// The coarsest and the finest zoom it has tiles of, as Web Mercator tiles (ADR-0049).
    pub min_zoom: u8,
    /// The finest.
    pub max_zoom: u8,
}

/// Why a raster chart was not added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RasterError {
    /// The compiler cannot be run.
    NoCompiler(String),
    /// The file is not a raster chart that can be read and placed.
    Refused(String),
    /// The store cannot be used.
    Store(String),
    /// The compiler stopped before it had finished.
    Stopped(String),
    /// The client stopped it.
    Cancelled,
}

impl fmt::Display for RasterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoCompiler(why) => write!(f, "the compiler cannot be run: {why}"),
            Self::Refused(why) => write!(f, "the chart is refused: {why}"),
            Self::Store(why) => write!(f, "the chart store cannot be used: {why}"),
            Self::Stopped(why) => write!(f, "the compiler stopped: {why}"),
            Self::Cancelled => f.write_str("cancelled"),
        }
    }
}

impl std::error::Error for RasterError {}

/// Adding and removing charts (SPEC-0198).
pub trait ChartChange {
    /// Compiles a BSB/KAP file (SPEC-0237) or an MBTiles file (SPEC-0239) into the store, with the compiler as its own process, in place of
    /// the raster chart of its number.
    ///
    /// # Errors
    ///
    /// The compiler cannot be run or stops, the file is refused, the store cannot be used, or
    /// `stop` was told. The store is then as before.
    fn add_raster(&mut self, file: &Path, stop: &Stop) -> Result<RasterChart, RasterError>;

    /// Removes a raster chart; whether there was one of the number.
    ///
    /// # Errors
    ///
    /// The store cannot be used.
    fn remove_raster(&mut self, number: &str) -> Result<bool, ChartQueryError>;

    /// Compiles the exchange set in `folder` into the store, with the compiler as its own
    /// process, and answers for each cell in the order it was done. `progress` is given each cell
    /// as soon as it is done. It returns when the compiler has ended, or has been ended because
    /// `stop` was told.
    ///
    /// # Errors
    ///
    /// The compiler cannot be run, the folder is not an exchange set, the store cannot be used,
    /// the compiler stopped before it had finished, or the client stopped it.
    fn add_set(
        &mut self,
        folder: &Path,
        progress: &mut dyn FnMut(&ChartImported),
        stop: &Stop,
    ) -> Result<Vec<ChartImported>, ChartImportError>;

    /// Removes a cell and forgets a cancellation of it; whether there was a cell of the name.
    ///
    /// # Errors
    ///
    /// The store cannot be used.
    fn remove(&mut self, name: &str) -> Result<bool, ChartQueryError>;

    /// The 28 characters by which a reseller of S-63 charts knows this system, or none without
    /// credentials (SPEC-0218).
    ///
    /// # Errors
    ///
    /// The compiler cannot be run, or the credentials cannot be read.
    fn user_permit(&mut self) -> Result<Option<String>, PermitError>;

    /// Installs the records of an S-63 permit file, and answers for each in its order.
    ///
    /// # Errors
    ///
    /// The compiler cannot be run, there are no credentials, the file is not a permit file, or
    /// the data directory cannot be written.
    fn add_permits(&mut self, file: &Path) -> Result<Vec<PermitImported>, PermitError>;

    /// The installed permits, in the order of cell and data server.
    ///
    /// # Errors
    ///
    /// The compiler cannot be run, or what is installed cannot be read.
    fn permits(&mut self) -> Result<Vec<ChartPermit>, PermitError>;

    /// Installs the certificate of the file in place of the one installed. Stored cells stay as
    /// they are; adding their sets again judges them by it.
    ///
    /// # Errors
    ///
    /// The compiler cannot be run, the file is not a certificate, or the data directory cannot be
    /// written. The installed one is then as it was.
    fn install_certificate(&mut self, file: &Path) -> Result<ChartCertificate, CertificateError>;

    /// The installed certificate, if one is.
    ///
    /// # Errors
    ///
    /// The compiler cannot be run, or what is installed cannot be read or is not a certificate.
    fn certificate(&mut self) -> Result<Option<ChartCertificate>, CertificateError>;
}

/// An installed permit for one cell (SPEC-0218). It does not hold the cell's keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartPermit {
    /// The cell it opens.
    pub cell: String,
    /// The data server that issued it, or empty if it does not say.
    pub server: String,
    /// Its last day, as year, month and day.
    pub expires: (u16, u8, u8),
    /// How it stands today.
    pub state: PermitState,
}

/// How a permit stands, by the system's date.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermitState {
    /// It has more than 30 days left.
    Valid,
    /// It has 30 days or less.
    Expiring,
    /// Its last day is past.
    Expired,
}

/// What became of one record of a permit file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermitImported {
    /// The cell the record names.
    pub cell: String,
    /// Why it was not installed, if it was not.
    pub refused: Option<String>,
}

/// Why something asked about permits was not done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PermitError {
    /// The compiler cannot be run.
    NoCompiler(String),
    /// There are no credentials, or the secret that holds them cannot be read.
    Credentials(String),
    /// The file is not a permit file.
    NotAPermitFile(String),
    /// The data directory cannot be used.
    Store(String),
    /// The compiler stopped before it had finished.
    Stopped(String),
}

impl fmt::Display for PermitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoCompiler(why) => write!(f, "the chart compiler cannot be run: {why}"),
            Self::Credentials(why) => write!(f, "the S-63 credentials cannot be used: {why}"),
            Self::NotAPermitFile(why) => write!(f, "not a permit file: {why}"),
            Self::Store(why) => write!(f, "the data directory cannot be used: {why}"),
            Self::Stopped(why) => write!(f, "the chart compiler stopped: {why}"),
        }
    }
}

impl std::error::Error for PermitError {}

/// What became of one cell of an exchange set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChartOutcome {
    /// It is new to the store.
    Added,
    /// It took the place of the stored one, or its updates were applied to it.
    Replaced,
    /// The stored cell is newer.
    Older {
        /// Whether that one was marked behind for what this one says.
        marked: bool,
    },
    /// It is cancelled, and the stored cell was removed.
    Removed,
    /// It is cancelled, and there was nothing to remove.
    Cancelled,
    /// The store holds a later cancellation of it, so it is not added.
    Withdrawn,
    /// It was refused.
    Refused {
        /// Whether the stored cell was marked behind.
        marked: bool,
        /// Why, as the compiler said it.
        why: String,
    },
    /// The set has only updates of it, and they brought nothing to the store.
    UpdatesOnly {
        /// Whether the stored cell was marked behind.
        marked: bool,
    },
}

/// The answer of an import for one cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartImported {
    /// Its name.
    pub name: String,
    /// What became of it.
    pub outcome: ChartOutcome,
    /// Set when the cell lacks an update it was given.
    pub behind: Option<ChartBehind>,
    /// What the compiler warned of.
    pub warnings: Vec<String>,
}

/// Why an import did not finish.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChartImportError {
    /// The compiler cannot be run.
    NoCompiler(String),
    /// The folder is not an exchange set that can be read.
    NotAnExchangeSet(String),
    /// The chart store cannot be used.
    Store(String),
    /// The compiler stopped before it had finished.
    Stopped {
        /// The cells it had finished, which stay as they say.
        done: Vec<ChartImported>,
        /// What is known of why.
        why: String,
    },
    /// The client stopped it.
    Cancelled {
        /// The cells it had finished, which stay as they say.
        done: Vec<ChartImported>,
    },
}

impl fmt::Display for ChartImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoCompiler(why) => write!(f, "the chart compiler cannot be run: {why}"),
            Self::NotAnExchangeSet(why) => write!(f, "not an exchange set: {why}"),
            Self::Store(why) => write!(f, "the chart store cannot be used: {why}"),
            Self::Stopped { done, why } => write!(
                f,
                "the chart compiler stopped after {} cells: {why}",
                done.len()
            ),
            Self::Cancelled { done } => {
                write!(f, "the import was stopped after {} cells", done.len())
            }
        }
    }
}

impl std::error::Error for ChartImportError {}

/// Why the charts gave no answer. No part of one is given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChartQueryError {
    /// A time of the request names no instant (SPEC-0293).
    Time(TimeRefused),
    /// The area or distance asked for is not one.
    BadRequest,
    /// The area holds more than [`MAX_CHART_FEATURES`].
    TooMany,
    /// The store is of another version, is damaged or cannot be read.
    Unreadable(String),
    /// Reading it failed.
    Failed(String),
    /// The routing profile asked for cannot be used; the text says why.
    Profile(String),
    /// The request gives no boat and this setting of it has no value.
    NoDimension(&'static str),
    /// The client stopped the solve.
    Stopped,
}

impl fmt::Display for ChartQueryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Time(why) => why.fmt(f),
            Self::BadRequest => f.write_str("the request is not a valid one"),
            Self::TooMany => f.write_str("the area holds too many features"),
            Self::Unreadable(why) => write!(f, "the chart store cannot be read: {why}"),
            Self::Failed(why) => write!(f, "reading the chart store failed: {why}"),
            Self::Profile(why) => write!(f, "the routing profile cannot be used: {why}"),
            Self::NoDimension(key) => {
                write!(f, "no boat is given and the setting {key} has no value")
            }
            Self::Stopped => f.write_str("the solve was stopped"),
        }
    }
}

impl std::error::Error for ChartQueryError {}

/// The features of an area.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChartFeatures {
    /// The features, in the order of cell name and place.
    pub features: Vec<ChartFeature>,
    /// The cells used: those that gave a feature or whose coverage meets the area.
    pub cells: Vec<ChartCell>,
    /// Whether the coverage of a cell meets the area. It does **not** say that all of the area is
    /// covered.
    pub charted: bool,
    /// Whether an unsurveyed area meets the area.
    pub unsurveyed: bool,
    /// Whether a zone of confidence C, D or unassessed meets the area.
    pub low_quality: bool,
}

/// A charted thing.
#[derive(Debug, Clone, PartialEq)]
pub struct ChartFeature {
    /// The name of its cell.
    pub cell: String,
    /// Where it is among the features of its cell, from 0.
    pub place: usize,
    /// What it is.
    pub class: ChartClass,
    /// Its class as the source wrote it.
    pub source: String,
    /// Its S-101 feature type, or the source's own name for it where S-101 has none.
    pub name: String,
    /// Its pieces that meet the area.
    pub pieces: Vec<ChartPiece>,
    /// Its typed values.
    pub values: ChartValues,
    /// Every other attribute, under its S-101 name.
    pub attributes: Vec<ChartAttribute>,
    /// What a mark or light shows.
    pub marks: Marks,
}

/// An attribute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartAttribute {
    /// Its S-101 name, with the path of its nesting.
    pub code: String,
    /// Its text; empty means written without a value.
    pub text: String,
    /// Whether it is in the national language.
    pub national: bool,
}

/// Part of the geometry of a feature.
#[derive(Debug, Clone, PartialEq)]
pub struct ChartPiece {
    /// Where it is.
    pub shape: ChartShape,
    /// Quality of position (QUAPOS), for the pieces of lines and points that state one.
    pub quality: ChartValue<u8>,
    /// Accuracy of position in metres (POSACC).
    pub accuracy: ChartValue<f64>,
}

/// The shape of a piece.
#[derive(Debug, Clone, PartialEq)]
pub enum ChartShape {
    /// A point.
    Point(Position),
    /// Soundings, each with its depth in metres.
    Soundings(Vec<(Position, f64)>),
    /// A run of a line.
    Line(Vec<Position>),
    /// Part of an area: its rings, none repeating its first position. A place is in it when it is
    /// inside an odd number of them. Edges added by cutting are inside the area.
    Area(Vec<Vec<Position>>),
}

/// One sector of a light, as charted. Codes are those of S-57 Appendix A.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LightSector {
    /// Where it starts (SECTR1).
    pub from: ChartValue<Angle>,
    /// Where it ends (SECTR2).
    pub to: ChartValue<Angle>,
    /// Its colours (COLOUR).
    pub colours: ChartValue<Vec<u8>>,
    /// When it is seen (LITVIS).
    pub visibility: ChartValue<Vec<u8>>,
    /// Its nominal range (VALNMR).
    pub range: ChartValue<Distance>,
    /// Its orientation (ORIENT).
    pub orientation: ChartValue<Angle>,
    /// Its rhythm (LITCHR).
    pub characteristic: ChartValue<u8>,
    /// Its group of flashes (SIGGRP).
    pub group: ChartValue<String>,
    /// Its period in seconds (SIGPER).
    pub period: ChartValue<f64>,
}

/// What a mark or a light shows, as charted. Codes are those of S-57 Appendix A.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Marks {
    /// Its name (OBJNAM).
    pub name: ChartValue<String>,
    /// Its colours (COLOUR).
    pub colours: ChartValue<Vec<u8>>,
    /// How they are arranged (COLPAT).
    pub colour_pattern: ChartValue<Vec<u8>>,
    /// The shape of a buoy (BOYSHP).
    pub buoy_shape: ChartValue<u8>,
    /// The shape of a beacon (BCNSHP).
    pub beacon_shape: ChartValue<u8>,
    /// The side of a channel (CATLAM).
    pub lateral: ChartValue<u8>,
    /// The quadrant of a cardinal mark (CATCAM).
    pub cardinal: ChartValue<u8>,
    /// The categories of a light (CATLIT).
    pub light_category: ChartValue<Vec<u8>>,
    /// The rhythm of a light (LITCHR).
    pub characteristic: ChartValue<u8>,
    /// Its group of flashes (SIGGRP).
    pub group: ChartValue<String>,
    /// Its period in seconds (SIGPER).
    pub period: ChartValue<f64>,
    /// When it is seen (LITVIS).
    pub visibility: ChartValue<Vec<u8>>,
    /// Its height in metres (HEIGHT).
    pub height: ChartValue<f64>,
    /// Its nominal range (VALNMR).
    pub range: ChartValue<Distance>,
    /// Its sectors, in the order written (SPEC-0210). The other values of a light with sectors
    /// tell of the first.
    pub sectors: Vec<LightSector>,
    /// Its orientation (ORIENT).
    pub orientation: ChartValue<Angle>,
}

/// What the charts say of the depth at a place, the first of these that applies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ChartedDepth {
    /// There is land.
    Land,
    /// There is an unsurveyed area.
    Unsurveyed,
    /// No cell covers the position.
    NoCoverage,
    /// Something there has no known depth. `shallowest` is the least of the known ones.
    Unknown {
        /// The shallowest known depth in metres.
        shallowest: Option<f64>,
    },
    /// The shallowest charted depth in metres; negative dries.
    Charted(f64),
}

/// The answer to a depth query.
#[derive(Debug, Clone, PartialEq)]
pub struct DepthAnswer {
    /// How deep.
    pub depth: ChartedDepth,
    /// Everything that counted.
    pub sources: Vec<DepthSource>,
    /// The cells used: those that cover the position or gave a source.
    pub cells: Vec<ChartCell>,
    /// The zone of confidence (CATZOC) at the position for each covering cell.
    pub zones: Vec<(String, ChartValue<u8>)>,
    /// Whether a covering cell has a zone C, D or unassessed, or states none.
    pub low_quality: bool,
}

/// One thing that counted in a depth query.
#[derive(Debug, Clone, PartialEq)]
pub struct DepthSource {
    /// The name of its cell.
    pub cell: String,
    /// Where it is among the features of its cell, from 0.
    pub place: usize,
    /// What it is.
    pub class: ChartClass,
    /// The depth it gives in metres, or none when it gives none: unknown, or land or an unsurveyed
    /// area.
    pub depth: Option<f64>,
    /// How far from the position it is; 0 when the position is in it.
    pub distance: Distance,
    /// The accuracy of its position in metres, where stated.
    pub accuracy: Option<f64>,
    /// The datum its depth is below, as a `VERDAT` code.
    pub datum: ChartValue<u8>,
}

/// A value that was not written, that could not be known, or that was given.
///
/// No default is ever put in the place of the first two.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum ChartValue<T> {
    /// Not written.
    #[default]
    Absent,
    /// Written empty, or not readable as what it should be.
    Unknown,
    /// Given.
    Given(T),
}

/// The typed values of a feature. Depths are positive downwards; a negative depth dries.
#[derive(Debug, Clone, Default, PartialEq)]
#[allow(missing_docs)] // The names are those of the S-57 attributes, given in SPEC-0185.
pub struct ChartValues {
    pub depth_from: ChartValue<f64>,
    pub depth_to: ChartValue<f64>,
    pub contour_depth: ChartValue<f64>,
    pub sounding_depth: ChartValue<f64>,
    pub vertical_clearance: ChartValue<f64>,
    pub closed_clearance: ChartValue<f64>,
    pub open_clearance: ChartValue<f64>,
    pub safe_clearance: ChartValue<f64>,
    pub horizontal_clearance: ChartValue<f64>,
    pub sounding_accuracy: ChartValue<f64>,
    pub position_accuracy: ChartValue<f64>,
    pub water_level: ChartValue<u8>,
    pub sounding_quality: ChartValue<Vec<u8>>,
    pub exposition: ChartValue<u8>,
    pub vertical_datum: ChartValue<u8>,
    pub coverage_category: ChartValue<u8>,
    pub zone_of_confidence: ChartValue<u8>,
    pub scale_minimum: ChartValue<u32>,
    /// The depth taken for a dredged area that charts none, from the areas beside it (SPEC-0204);
    /// absent for every other feature.
    pub depth_taken: ChartValue<f64>,
    /// The shallowest depth area beside a dredged area (SPEC-0204); absent where none is, and
    /// for every other feature.
    pub depth_beside: ChartValue<f64>,
}

impl ChartValues {
    /// The least depth of a depth area or dredged area: the charted one, or else the one taken.
    #[must_use]
    pub fn area_depth(&self) -> Option<f64> {
        match (&self.depth_from, &self.depth_taken) {
            (ChartValue::Given(depth), _) | (_, ChartValue::Given(depth)) => Some(*depth),
            _ => None,
        }
    }
}

/// Why a cell does not hold every update it was given (SPEC-0186).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartStaleness {
    /// The next update is not there.
    Missing,
    /// The next update given is not the next number.
    Sequence,
    /// The next update does not match its checksum.
    Checksum,
    /// The next update is damaged, or would damage the cell.
    Damaged,
    /// The next update is for another cell or another edition.
    OtherCell,
    /// A new edition of the cell has been published.
    NewEdition,
    /// The permit of a protected cell has expired, so newer data may not be had (SPEC-0218).
    PermitExpired,
    /// The data server's product listing names a newer edition or update, or says the cell is
    /// cancelled (SPEC-0218).
    Listed,
}

/// A cell that is older than the updates published for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChartBehind {
    /// The number of the first update it does not hold.
    pub next: u32,
    /// Why it does not.
    pub why: ChartStaleness,
}

/// What a cell says of itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartCell {
    /// The cell's name.
    pub name: String,
    /// The producing agency.
    pub agency: u16,
    /// The edition number.
    pub edition: u32,
    /// The number of the last update in the data; 0 is the base cell.
    pub update: u32,
    /// The issue date as year, month and day.
    pub issued: (u16, u8, u8),
    /// Set when the cell lacks an update it was given. Such a cell is not current.
    pub behind: Option<ChartBehind>,
    /// The intended usage (navigational purpose), 1 to 6.
    pub usage: ChartValue<u8>,
    /// The compilation scale's denominator.
    pub scale: ChartValue<u32>,
    /// The datum of heights, as a `VERDAT` code.
    pub vertical_datum: ChartValue<u8>,
    /// The datum of depths, as a `VERDAT` code.
    pub sounding_datum: ChartValue<u8>,
    /// Whether who signed its data was established (SPEC-0213).
    pub signing: ChartSigning,
}

/// Whether who signed the data of a stored cell was established (SPEC-0213).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ChartSigning {
    /// It carries no signature: an S-57 cell that is not protected.
    #[default]
    NotSigned,
    /// Every file it was built from was signed under the installed certificate.
    Verified,
    /// Who signed some of it was not established.
    Unverified,
}

/// The certificate that signatures of chart data have to lead to (SPEC-0213).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartCertificate {
    /// Whom it was issued to.
    pub subject: String,
    /// Its last day, as year, month and day.
    pub expires: (u16, u8, u8),
    /// Whether that day is past.
    pub expired: bool,
}

/// Why the certificate was not installed or read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CertificateError {
    /// The compiler cannot be run.
    NoCompiler(String),
    /// The file is not a certificate, or cannot be read.
    NotACertificate(String),
    /// The data directory cannot be used.
    Store(String),
    /// The compiler stopped before it had finished.
    Stopped(String),
}

impl fmt::Display for CertificateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoCompiler(why) => write!(f, "the chart compiler cannot be run: {why}"),
            Self::NotACertificate(why) => write!(f, "not a certificate: {why}"),
            Self::Store(why) => write!(f, "the data directory cannot be used: {why}"),
            Self::Stopped(why) => write!(f, "the chart compiler stopped: {why}"),
        }
    }
}

impl std::error::Error for CertificateError {}

/// The object classes the engine acts on, and [`ChartClass::Other`].
///
/// The list is closed, so that a new class makes the compiler point at every place that must handle
/// it. `Other` never means safe water.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(missing_docs)] // The names say what each is; the source standard defines them.
pub enum ChartClass {
    DepthArea,
    DredgedArea,
    DepthContour,
    Soundings,
    Land,
    Coastline,
    UnderwaterRock,
    Wreck,
    Obstruction,
    ShorelineConstruction,
    Pontoon,
    FloatingDock,
    Hulk,
    Pylon,
    Dam,
    Dyke,
    Causeway,
    Gate,
    LockBasin,
    MooringFacility,
    OffshorePlatform,
    FishingFacility,
    Pile,
    MarineFarm,
    OilBarrier,
    LogPond,
    Bridge,
    OverheadCable,
    OverheadPipe,
    Conveyor,
    LateralBuoy,
    CardinalBuoy,
    IsolatedDangerBuoy,
    SafeWaterBuoy,
    SpecialBuoy,
    LateralBeacon,
    CardinalBeacon,
    IsolatedDangerBeacon,
    SafeWaterBeacon,
    SpecialBeacon,
    LightFloat,
    LightVessel,
    Light,
    Daymark,
    Topmark,
    RestrictedArea,
    AnchorageArea,
    SubmarineCable,
    CableArea,
    SubmarinePipeline,
    PipelineArea,
    MilitaryPracticeArea,
    CautionArea,
    PrecautionaryArea,
    Fairway,
    DeepWaterRouteCentreline,
    DeepWaterRoutePart,
    TwoWayRoutePart,
    RecommendedTrack,
    RecommendedCentreline,
    NavigationLine,
    TrafficLane,
    TrafficRoundabout,
    TrafficCrossing,
    TrafficBoundary,
    TrafficSeparationLine,
    TrafficSeparationZone,
    InshoreTrafficZone,
    Coverage,
    CompilationScale,
    DataQuality,
    UnsurveyedArea,
    SoundingDatumArea,
    VerticalDatumArea,
    BuoyageSystem,
    /// Where the direction of buoyage is stated (SPEC-0205).
    LocalDirectionOfBuoyage,
    /// Charted overfalls, tide rips, eddies, breakers and bombora (SPEC-0230).
    WaterTurbulence,
    /// Any other class; the feature keeps its source code.
    Other,
}

/// The classes that are alike to a route or a check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChartGroup {
    /// Depth areas, contours and soundings.
    Depth,
    /// Land and coastline.
    Land,
    /// Rocks, wrecks and obstructions.
    Danger,
    /// Built or moored things in the water.
    Structure,
    /// Things passed under.
    Overhead,
    /// Buoys, beacons and lights.
    Mark,
    /// Restricted areas and cautions.
    Restriction,
    /// Fairways, tracks and traffic schemes.
    Channel,
    /// What the chart covers, at what scale and how well.
    Coverage,
    /// Datum and buoyage areas.
    Datum,
    /// Anything else.
    Other,
}

impl ChartClass {
    /// Every class.
    pub const ALL: [Self; 78] = [
        Self::DepthArea,
        Self::DredgedArea,
        Self::DepthContour,
        Self::Soundings,
        Self::Land,
        Self::Coastline,
        Self::UnderwaterRock,
        Self::Wreck,
        Self::Obstruction,
        Self::ShorelineConstruction,
        Self::Pontoon,
        Self::FloatingDock,
        Self::Hulk,
        Self::Pylon,
        Self::Dam,
        Self::Dyke,
        Self::Causeway,
        Self::Gate,
        Self::LockBasin,
        Self::MooringFacility,
        Self::OffshorePlatform,
        Self::FishingFacility,
        Self::Pile,
        Self::MarineFarm,
        Self::OilBarrier,
        Self::LogPond,
        Self::Bridge,
        Self::OverheadCable,
        Self::OverheadPipe,
        Self::Conveyor,
        Self::LateralBuoy,
        Self::CardinalBuoy,
        Self::IsolatedDangerBuoy,
        Self::SafeWaterBuoy,
        Self::SpecialBuoy,
        Self::LateralBeacon,
        Self::CardinalBeacon,
        Self::IsolatedDangerBeacon,
        Self::SafeWaterBeacon,
        Self::SpecialBeacon,
        Self::LightFloat,
        Self::LightVessel,
        Self::Light,
        Self::Daymark,
        Self::Topmark,
        Self::RestrictedArea,
        Self::AnchorageArea,
        Self::SubmarineCable,
        Self::CableArea,
        Self::SubmarinePipeline,
        Self::PipelineArea,
        Self::MilitaryPracticeArea,
        Self::CautionArea,
        Self::PrecautionaryArea,
        Self::Fairway,
        Self::DeepWaterRouteCentreline,
        Self::DeepWaterRoutePart,
        Self::TwoWayRoutePart,
        Self::RecommendedTrack,
        Self::RecommendedCentreline,
        Self::NavigationLine,
        Self::TrafficLane,
        Self::TrafficRoundabout,
        Self::TrafficCrossing,
        Self::TrafficBoundary,
        Self::TrafficSeparationLine,
        Self::TrafficSeparationZone,
        Self::InshoreTrafficZone,
        Self::Coverage,
        Self::CompilationScale,
        Self::DataQuality,
        Self::UnsurveyedArea,
        Self::SoundingDatumArea,
        Self::VerticalDatumArea,
        Self::BuoyageSystem,
        Self::LocalDirectionOfBuoyage,
        Self::WaterTurbulence,
        Self::Other,
    ];

    /// The name the chart store knows it by.
    #[must_use]
    pub fn name(self) -> String {
        format!("{self:?}")
    }

    /// The class of a name.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|class| class.name() == name)
    }

    /// The group of the class.
    #[must_use]
    pub const fn group(self) -> ChartGroup {
        use ChartClass as C;
        match self {
            C::DepthArea | C::DredgedArea | C::DepthContour | C::Soundings => ChartGroup::Depth,
            C::Land | C::Coastline => ChartGroup::Land,
            C::UnderwaterRock | C::Wreck | C::Obstruction => ChartGroup::Danger,
            C::ShorelineConstruction
            | C::Pontoon
            | C::FloatingDock
            | C::Hulk
            | C::Pylon
            | C::Dam
            | C::Dyke
            | C::Causeway
            | C::Gate
            | C::LockBasin
            | C::MooringFacility
            | C::OffshorePlatform
            | C::FishingFacility
            | C::Pile
            | C::MarineFarm
            | C::OilBarrier
            | C::LogPond => ChartGroup::Structure,
            C::Bridge | C::OverheadCable | C::OverheadPipe | C::Conveyor => ChartGroup::Overhead,
            C::LateralBuoy
            | C::CardinalBuoy
            | C::IsolatedDangerBuoy
            | C::SafeWaterBuoy
            | C::SpecialBuoy
            | C::LateralBeacon
            | C::CardinalBeacon
            | C::IsolatedDangerBeacon
            | C::SafeWaterBeacon
            | C::SpecialBeacon
            | C::LightFloat
            | C::LightVessel
            | C::Light
            | C::Daymark
            | C::Topmark => ChartGroup::Mark,
            C::RestrictedArea
            | C::AnchorageArea
            | C::SubmarineCable
            | C::CableArea
            | C::SubmarinePipeline
            | C::PipelineArea
            | C::MilitaryPracticeArea
            | C::CautionArea
            | C::PrecautionaryArea => ChartGroup::Restriction,
            C::Fairway
            | C::DeepWaterRouteCentreline
            | C::DeepWaterRoutePart
            | C::TwoWayRoutePart
            | C::RecommendedTrack
            | C::RecommendedCentreline
            | C::NavigationLine
            | C::TrafficLane
            | C::TrafficRoundabout
            | C::TrafficCrossing
            | C::TrafficBoundary
            | C::TrafficSeparationLine
            | C::TrafficSeparationZone
            | C::InshoreTrafficZone => ChartGroup::Channel,
            C::Coverage | C::CompilationScale | C::DataQuality | C::UnsurveyedArea => {
                ChartGroup::Coverage
            }
            C::SoundingDatumArea
            | C::VerticalDatumArea
            | C::BuoyageSystem
            | C::LocalDirectionOfBuoyage => ChartGroup::Datum,
            C::WaterTurbulence | C::Other => ChartGroup::Other,
        }
    }
}
