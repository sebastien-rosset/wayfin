//! Forecasts: the datasets of a data directory and sampling them (SPEC-0220). SI units, angles in
//! radians, times in milliseconds since 1970 UTC.

use crate::{TimeRefused, When};
use std::fmt;

use crate::{Area, Position};

#[cfg(test)]
mod tests;

/// A dataset in one data directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DatasetId(pub u64);

impl fmt::Display for DatasetId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Which run of which model: what makes a dataset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModelRun {
    /// Originating centre (GRIB2 common code table C-11).
    pub centre: u16,
    /// The centre's number for the model.
    pub process: u8,
    /// The run's reference time.
    pub run: i64,
    /// Ensemble member; `None` for a forecast that is not of an ensemble.
    pub member: Option<u8>,
}

impl ModelRun {
    /// What must be said of whose data this is, where the licence asks for it.
    #[must_use]
    pub fn attribution(self) -> Option<&'static str> {
        match self.centre {
            // Offenbach, Deutscher Wetterdienst.
            78 => Some("Source: Deutscher Wetterdienst, CC BY 4.0"),
            // Toulouse, Météo-France.
            84 | 85 => Some("Source: Météo-France, Licence Ouverte 2.0"),
            // ECMWF, whose open data is CC BY 4.0.
            98 => Some("Contains ECMWF open data (www.ecmwf.int), CC BY 4.0"),
            _ => None,
        }
    }
}

/// What the depth of a current is measured as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurrentDepth {
    /// The average of a layer.
    LayerAverage,
    /// Below the sea surface.
    BelowSurface,
    /// Below the vertical datum.
    BelowDatum,
    /// Above the sea bottom.
    AboveBottom,
}

/// What a current or water level dataset holds, and what qualifies its values (SPEC-0261).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WaterProduct {
    /// Surface currents.
    Current {
        /// Metres, never negative.
        depth: f64,
        /// What the depth is measured as.
        kind: CurrentDepth,
    },
    /// Water levels.
    Level {
        /// The S-100 code of the vertical datum, or the EPSG code when `epsg`.
        datum: u16,
        /// The code is EPSG's.
        epsg: bool,
    },
}

/// A current or water level forecast: what makes its dataset (SPEC-0261).
#[derive(Debug, Clone, PartialEq)]
pub struct WaterRun {
    /// What it holds.
    pub product: WaterProduct,
    /// The area's name, as the file gives it.
    pub area: String,
    /// Its first time step, which with the rest identifies the run (SPEC-0261).
    pub start: i64,
    /// When it was issued: the earliest of its files.
    pub issued: i64,
}

/// Whose forecast a dataset is.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// A run of a weather or wave model, from GRIB.
    Model(ModelRun),
    /// A current or water level forecast.
    Water(WaterRun),
}

impl Source {
    /// The reference time, which its age counts from.
    #[must_use]
    pub fn run(&self) -> i64 {
        match self {
            Self::Model(model) => model.run,
            Self::Water(water) => water.issued,
        }
    }

    /// What must be said of whose data this is, where the licence asks for it.
    #[must_use]
    pub fn attribution(&self) -> Option<&'static str> {
        match self {
            Self::Model(model) => model.attribution(),
            Self::Water(_) => None,
        }
    }
}

impl From<ModelRun> for Source {
    fn from(model: ModelRun) -> Self {
        Self::Model(model)
    }
}

/// What a value is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Measure {
    /// Wind at 10 m.
    Wind,
    /// Wind gust, m/s.
    Gust,
    /// Pressure at mean sea level, Pa.
    Pressure,
    /// The part of the sky that cloud of all heights covers, 0 to 1 (SPEC-0305).
    CloudCover,
    /// The same of low cloud alone (SPEC-0355).
    LowCloud,
    /// The same of middle cloud alone.
    MiddleCloud,
    /// The same of high cloud alone.
    HighCloud,
    /// Rain, snow and hail together as liquid water, kg/m²/s: 1 is 3600 mm/h.
    Precipitation,
    /// What falls, if anything does.
    PrecipitationType,
    /// How far one can see, m.
    Visibility,
    /// Significant height of wind waves and swell together, m.
    WaveHeight,
    /// Direction the primary waves come from.
    PrimaryWaveDirection,
    /// Mean direction the waves come from.
    MeanWaveDirection,
    /// Primary wave mean period, s.
    PrimaryWavePeriod,
    /// Mean wave period, s.
    MeanWavePeriod,
    /// Peak wave period, s.
    PeakWavePeriod,
    /// Current at the dataset's depth.
    Current,
    /// Height of the water above the dataset's vertical datum, m.
    WaterLevel,
}

impl Measure {
    /// The unit of the number: of the speed for wind.
    #[must_use]
    pub fn unit(self) -> &'static str {
        match self {
            Self::Wind | Self::Gust | Self::Current => "m/s",
            Self::Pressure => "Pa",
            Self::CloudCover | Self::LowCloud | Self::MiddleCloud | Self::HighCloud => "1",
            Self::Precipitation => "kg/m²/s",
            Self::PrecipitationType => "",
            Self::WaveHeight | Self::WaterLevel | Self::Visibility => "m",
            Self::PrimaryWaveDirection | Self::MeanWaveDirection => "rad",
            Self::PrimaryWavePeriod | Self::MeanWavePeriod | Self::PeakWavePeriod => "s",
        }
    }
}

/// How a value was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForecastQuality {
    /// On a grid point at a time step.
    Exact,
    /// Between points or steps.
    Interpolated,
    /// After the last step or before the first: no value.
    BeyondHorizon,
    /// The dataset has no value there: no value.
    Missing,
}

/// What falls (SPEC-0355).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrecipitationType {
    /// Nothing.
    None,
    /// Rain or drizzle.
    Rain,
    /// Rain or drizzle that freezes on what it meets.
    FreezingRain,
    /// Snow, wet snow among it.
    Snow,
    /// Rain and snow together, or sleet.
    Mixed,
    /// Ice pellets, hail or graupel.
    IcePellets,
}

impl PrecipitationType {
    /// Every type, in the order of the codes that fields of types are kept as.
    pub const ALL: [Self; 6] = [
        Self::None,
        Self::Rain,
        Self::FreezingRain,
        Self::Snow,
        Self::Mixed,
        Self::IcePellets,
    ];
}

/// A sampled value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Amount {
    /// A number in the unit of the measure.
    Number(f64),
    /// The direction something comes from, clockwise from true north, from 0 up to a turn.
    From(f64),
    /// What falls.
    Precipitation(PrecipitationType),
    /// Wind: its speed in m/s and the direction it comes from.
    Wind {
        /// Speed.
        speed: f64,
        /// Direction it comes from.
        from: f64,
    },
    /// Current: its speed in m/s and the direction it flows towards, its set and drift.
    Current {
        /// Speed.
        speed: f64,
        /// Direction it flows towards.
        towards: f64,
    },
}

/// One measure of one dataset at a place and time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sampled {
    /// What it is of.
    pub measure: Measure,
    /// How it was found.
    pub quality: ForecastQuality,
    /// `None` when the quality says there is no value.
    pub amount: Option<Amount>,
}

/// What one dataset says of a place and time.
#[derive(Debug, Clone, PartialEq)]
pub struct ForecastSample {
    /// The dataset.
    pub dataset: DatasetId,
    /// Whose forecast.
    pub source: Source,
    /// Milliseconds from the run to now; negative when the clock is before it.
    pub age: i64,
    /// Its measures, in the order of [`Measure`].
    pub values: Vec<Sampled>,
}

/// A dataset as it is listed.
#[derive(Debug, Clone, PartialEq)]
pub struct DatasetSummary {
    /// Its id.
    pub id: DatasetId,
    /// Whose forecast.
    pub source: Source,
    /// What it has, in the order of [`Measure`].
    pub measures: Vec<Measure>,
    /// The part of the world its grids span.
    pub area: Area,
    /// Its first valid time.
    pub first: i64,
    /// Its last valid time.
    pub last: i64,
    /// The bytes its values take.
    pub bytes: u64,
}

/// What an import did. A field is one quantity of the file at one time step.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Imported {
    /// The datasets the file has fields of.
    pub datasets: Vec<DatasetId>,
    /// Fields that were not there before.
    pub added: usize,
    /// Fields that replaced one with other values.
    pub replaced: usize,
    /// Fields that were there already.
    pub unchanged: usize,
    /// Fields of the file that are not read.
    pub skipped: usize,
}

/// What to download (SPEC-0221).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Download {
    /// Whose forecast.
    pub model: ForecastModel,
    /// The area wanted.
    pub area: Area,
    /// Wind, gust, pressure, cloud cover and precipitation.
    pub wind: bool,
    /// Wave height, direction and period.
    pub waves: bool,
    /// How far ahead of the run.
    pub hours: u32,
    /// Hours between forecast times.
    pub step: u32,
}

/// Whose forecast to download (SPEC-0221 to SPEC-0225).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ForecastModel {
    /// NOAA's GFS and GFS-Wave.
    #[default]
    Gfs,
    /// ECMWF's IFS.
    Ifs,
    /// ECMWF's machine-learned AIFS.
    Aifs,
    /// Météo-France's AROME, of 0.025° over France and around it.
    Arome,
    /// NOAA's HRRR, of 3 km over the contiguous United States.
    Hrrr,
    /// Deutscher Wetterdienst's ICON-EU, of about 7 km over Europe.
    IconEu,
}

/// A part of a download: one model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Product {
    /// GFS: wind, gust and pressure.
    Wind,
    /// GFS-Wave.
    Waves,
}

/// What one model gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductDownload {
    /// Which model.
    pub product: Product,
    /// The run's reference time; `None` when no run was found.
    pub run: Option<i64>,
    /// The forecast hours kept, in order.
    pub hours: Vec<u32>,
    /// The bytes received.
    pub bytes: u64,
    /// The forecast hour that failed and why.
    pub failed: Option<(u32, String)>,
}

/// What a download did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Downloaded {
    /// One for each model asked for, in the order wind, waves.
    pub products: Vec<ProductDownload>,
    /// Whether the caller stopped it.
    pub stopped: bool,
}

/// What one NOAA model gave of a current download (SPEC-0281).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentModelDownload {
    /// NOAA's short name of the model, such as `sfbofs`.
    pub model: String,
    /// The run taken; `None` when none was found.
    pub run: Option<i64>,
    /// Files fetched and kept.
    pub files: usize,
    /// Files that were kept before, and not fetched.
    pub held: usize,
    /// The bytes of the files received.
    pub bytes: u64,
    /// The first thing that failed.
    pub failed: Option<String>,
}

/// What a current download did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentsDownloaded {
    /// One for each model that may cover the area.
    pub models: Vec<CurrentModelDownload>,
    /// Whether the caller stopped it.
    pub stopped: bool,
}

/// A request for a forecast to send by email (SPEC-0253).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmailRequest {
    /// Whom to send it to.
    pub to: String,
    /// Its text; the subject is free.
    pub body: String,
    /// About how large the reply is.
    pub estimated_bytes: u64,
}

/// Why an operation on forecasts failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ForecastError {
    /// A time of the request names no instant (SPEC-0293).
    Time(TimeRefused),
    /// The file is not imported; nothing of it is kept.
    Refused(String),
    /// The download or email request is out of range; nothing is asked.
    BadRequest(String),
    /// There is no dataset with this id.
    NotFound(DatasetId),
    /// The store cannot be read; it is left as it is.
    Unreadable(String),
    /// The database failed.
    Failed(String),
}

impl fmt::Display for ForecastError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Time(why) => why.fmt(f),
            Self::Refused(why) => write!(f, "not imported: {why}"),
            Self::BadRequest(why) => write!(f, "not downloaded: {why}"),
            Self::NotFound(id) => write!(f, "no forecast has the id {id}"),
            Self::Unreadable(why) => write!(f, "the forecasts cannot be read: {why}"),
            Self::Failed(why) => write!(f, "the forecasts failed: {why}"),
        }
    }
}

impl std::error::Error for ForecastError {}

/// The forecasts of one data directory, as far as reading goes (ADR-0003, the read group).
pub trait ForecastRead {
    /// The datasets, in the order they were added.
    ///
    /// # Errors
    ///
    /// When the store fails.
    fn datasets(&self) -> Result<Vec<DatasetSummary>, ForecastError>;

    /// What each dataset that covers the place says of each place and time, in the order asked.
    ///
    /// # Errors
    ///
    /// When the store fails.
    fn sample(&self, at: &[(Position, When)]) -> Result<Vec<Vec<ForecastSample>>, ForecastError>;

    /// The email that asks for a forecast on a grid of `spacing` degrees, for a link that carries
    /// only mail. The reply is a file to import.
    ///
    /// # Errors
    ///
    /// When it is not something that can be asked for.
    fn email_request(&self, wanted: &Download, spacing: f64)
    -> Result<EmailRequest, ForecastError>;
}

/// The operations that change the forecasts (ADR-0003, the change group).
pub trait ForecastChange {
    /// Imports a GRIB2 file, all of it or none.
    ///
    /// # Errors
    ///
    /// When the file is refused or the store fails.
    fn import(&mut self, grib: &[u8]) -> Result<Imported, ForecastError>;

    /// Downloads a forecast and imports it, one answer at a time. `progress` is told how many
    /// answers are done of how many, and stops the download by returning `false`. It is also told
    /// with the count unchanged between the requests of an answer (SPEC-0254).
    ///
    /// # Errors
    ///
    /// When the request is out of range or the store fails. A model that cannot be downloaded is
    /// said in the report.
    fn download(
        &mut self,
        request: &Download,
        progress: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Result<Downloaded, ForecastError>;

    /// Downloads NOAA's current forecasts of an area and imports them (SPEC-0281). `progress` is
    /// told how many files and models are done of how many known, and stops it by returning
    /// `false`.
    ///
    /// # Errors
    ///
    /// When no model covers the area or the store fails. A model or file that fails is said in the
    /// report.
    fn download_currents(
        &mut self,
        area: Area,
        progress: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Result<CurrentsDownloaded, ForecastError>;

    /// Deletes a dataset.
    ///
    /// # Errors
    ///
    /// When there is none with this id, or the store fails.
    fn delete(&mut self, id: DatasetId) -> Result<(), ForecastError>;
}
