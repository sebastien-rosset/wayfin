//! Tides: the stations of a data directory and what they predict (SPEC-0256). SI units, angles in
//! radians, times in milliseconds since 1970 UTC.

use crate::{TimeRefused, When};
use std::fmt;

use crate::{Area, Position};

/// What a station is of.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TideKind {
    /// The height of the water above the station's datum, m.
    Height,
    /// The speed of the stream along its flood axis, m/s: positive floods, negative ebbs.
    Stream {
        /// The direction the flood sets towards, from true north.
        flood: f64,
        /// How deep the values are, m, where it is known.
        depth: Option<f64>,
    },
}

/// A tide or current station.
#[derive(Debug, Clone, PartialEq)]
pub struct TideStation {
    /// NOAA's id of it.
    pub id: String,
    /// NOAA's name of it.
    pub name: String,
    /// Where it is.
    pub position: Position,
    /// What it is of.
    pub kind: TideKind,
    /// The datum its heights are above, such as `MLLW` or `LAT`; `None` for a stream.
    pub datum: Option<String>,
    /// The credit its source's licence requires wherever its data is shown.
    pub attribution: Option<String>,
    /// For a subordinate station, the id of the station whose constants its turns are worked out
    /// from (SPEC-0342). It has turns only: [`TideRead::predict`] refuses it.
    pub reference: Option<String>,
}

/// Where stations are downloaded from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TideSource {
    /// NOAA, and Open Waters' database too where NOAA has no station with heights (SPEC-0257).
    #[default]
    Automatic,
    /// NOAA CO-OPS: US waters, tides and currents (SPEC-0256).
    Noaa,
    /// Open Waters' database: tides elsewhere (SPEC-0257).
    OpenWaters,
}

/// What a station predicts at the times asked for.
#[derive(Debug, Clone, PartialEq)]
pub struct TidePrediction {
    /// The station.
    pub station: TideStation,
    /// One value for each time, in the order asked: m or m/s as [`TideKind`] says.
    pub values: Vec<f64>,
}

/// What happens at a [`TideEvent`] (SPEC-0300).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TideEventKind {
    /// The water stops rising.
    High,
    /// The water stops falling.
    Low,
    /// The stream passes zero along its flood axis.
    Slack,
    /// The flood is strongest.
    MaxFlood,
    /// The ebb is strongest.
    MaxEbb,
}

/// One turn of a tide or of a stream.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TideEvent {
    /// When, ms since 1970 UTC.
    pub time: i64,
    /// What happens.
    pub kind: TideEventKind,
    /// The height, m, or the speed, m/s (negative ebbs), then.
    pub value: f64,
}

/// The events of a station between two instants.
#[derive(Debug, Clone, PartialEq)]
pub struct TideEvents {
    /// The station.
    pub station: TideStation,
    /// In order of time.
    pub events: Vec<TideEvent>,
}

/// What a download of stations did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TidesDownloaded {
    /// The stations fetched and kept.
    pub stations: usize,
    /// The stations that were not, and why.
    pub failed: Vec<(String, String)>,
    /// Whether the caller stopped it before the end.
    pub stopped: bool,
    /// Whether it ended early because the server no longer answered.
    pub unanswered: bool,
    /// Whether nothing was fetched because the database release that the registry lists is the one
    /// already imported for this area (SPEC-0257).
    pub current: bool,
}

/// Which kept stations to remove (SPEC-0256).
#[derive(Debug, Clone, PartialEq)]
pub enum TideRemoval {
    /// Those in an area.
    Area(Area),
    /// The one of an id.
    Id(String),
}

/// Why something about tides was not done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TideError {
    /// A time of the request names no instant (SPEC-0293).
    Time(TimeRefused),
    /// It is not something that can be asked for; nothing is done.
    BadRequest(String),
    /// There is no station with this id.
    NotFound(String),
    /// The list of stations did not come; nothing is kept.
    Unfetched(String),
    /// The store cannot be read; it is left as it is.
    Unreadable(String),
    /// The database failed.
    Failed(String),
}

impl fmt::Display for TideError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Time(why) => why.fmt(f),
            Self::BadRequest(why) => write!(f, "not done: {why}"),
            Self::NotFound(id) => write!(f, "no tide station has the id {id}"),
            Self::Unfetched(why) => write!(f, "the stations were not fetched: {why}"),
            Self::Unreadable(why) => write!(f, "the tide stations cannot be read: {why}"),
            Self::Failed(why) => write!(f, "the tide stations failed: {why}"),
        }
    }
}

impl std::error::Error for TideError {}

/// The tide stations of one data directory, as far as reading goes (ADR-0003, the read group).
pub trait TideRead {
    /// The stations in an area, by id.
    ///
    /// # Errors
    ///
    /// When it is not an area, or the store fails.
    fn stations(&self, area: Area) -> Result<Vec<TideStation>, TideError>;

    /// What a station predicts at each time.
    ///
    /// # Errors
    ///
    /// When there is no such station, there are more than 100,000 times, or the store fails.
    fn predict(&self, id: &str, times: &[When]) -> Result<TidePrediction, TideError>;

    /// A station's high and low waters, or slacks and maxima, from one instant to another, both
    /// included (SPEC-0300).
    ///
    /// # Errors
    ///
    /// When there is no such station, the span is backwards or longer than 366 days, or the store
    /// fails, or a time is refused (SPEC-0293).
    fn events(&self, id: &str, from: &When, to: &When) -> Result<TideEvents, TideError>;
}

/// The operations that change the tide stations (ADR-0003, the change group).
pub trait TideChange {
    /// Fetches the stations of an area and keeps each as it comes. `progress` is told how many
    /// stations are done of how many, and stops the download by returning `false`. It is also told
    /// with the count unchanged between requests.
    ///
    /// # Errors
    ///
    /// When the area is not one or has too many stations, the lists do not come, or the store
    /// fails.
    fn download(
        &mut self,
        area: Area,
        source: TideSource,
        progress: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Result<TidesDownloaded, TideError>;

    /// Keeps the stations of an area from an Open Waters database file, all of them or none.
    ///
    /// # Errors
    ///
    /// When the area is not one, the file is refused or the store fails.
    fn import(&mut self, database: &[u8], area: Area) -> Result<TidesDownloaded, TideError>;

    /// Removes kept stations, tide and current, and says how many there were.
    ///
    /// # Errors
    ///
    /// When the area is not one, no station has the id, or the store fails.
    fn remove(&mut self, which: &TideRemoval) -> Result<usize, TideError>;
}
