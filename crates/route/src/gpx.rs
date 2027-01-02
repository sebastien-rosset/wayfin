//! GPX 1.1, written and read (SPEC-0103). Pure; reading takes any bytes without panicking.

use engine_api::{Id, Route, Track, Waypoint};

mod point_fix;
mod point_values;
mod reader;
mod time;
mod writer;

pub use point_fix::{PATHS as FIX_PATHS, PointFix};
pub use point_values::PATHS as VALUE_PATHS;
pub use reader::read;
pub use writer::{with_tracks, write};

/// The largest file that is read, in bytes.
pub const MAX_BYTES: usize = engine_api::MAX_GPX_BYTES;
/// The most points, of waypoints and routes together, that one file may hold.
pub const MAX_FILE_POINTS: usize = 100_000;
/// The most tracks of one file.
pub const MAX_FILE_TRACKS: usize = 1_000;
/// The namespace of what GPX has no element for.
pub const NAMESPACE: &str = "urn:x-marine:gpx:1";

/// A thing of a file, with its id when it was written by the engine.
#[derive(Debug, Clone, PartialEq)]
pub struct Item<T> {
    /// Its id in the library that wrote the file.
    pub id: Option<Id>,
    /// What it holds.
    pub data: T,
}

/// What a file holds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Document {
    /// Its waypoints.
    pub waypoints: Vec<Item<Waypoint>>,
    /// Its routes.
    pub routes: Vec<Item<Route>>,
    /// Why each thing that is not here was left out.
    pub skipped: Vec<String>,
    /// Its tracks.
    pub tracks: Vec<Item<Track>>,
    /// Other elements that are not kept.
    pub dropped: usize,
}

/// Why nothing of a file is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// Larger than [`MAX_BYTES`].
    TooLarge,
    /// More than [`MAX_FILE_POINTS`].
    TooManyPoints,
    /// More than [`MAX_FILE_TRACKS`].
    TooManyTracks,
    /// It declares a document type.
    DocumentType,
    /// Not UTF-8.
    NotUtf8,
    /// Not well-formed XML, or not a GPX document.
    NotGpx(String),
    /// Not well-formed XML, or not an RTZ route.
    NotRtz(String),
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLarge => f.write_str("the file is larger than 100 MB"),
            Self::TooManyPoints => f.write_str("the file holds more than 100000 points"),
            Self::TooManyTracks => f.write_str("the file holds more than 1000 tracks"),
            Self::DocumentType => f.write_str("the file has a document type definition"),
            Self::NotUtf8 => f.write_str("the file is not UTF-8"),
            Self::NotGpx(why) => write!(f, "not a GPX file: {why}"),
            Self::NotRtz(why) => write!(f, "not an RTZ file: {why}"),
        }
    }
}

impl std::error::Error for Refused {}

#[cfg(test)]
mod tests;
