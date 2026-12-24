//! GPX 1.1, written and read (SPEC-0103). Pure; reading takes any bytes without panicking.

use crate::library::{Id, Route, Waypoint};

/// The largest file that is read, in bytes.
pub const MAX_BYTES: usize = 100_000_000;
/// The most points, of waypoints and routes together, that one file may hold.
pub const MAX_FILE_POINTS: usize = 100_000;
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
    /// Tracks, which the library does not take.
    pub tracks: usize,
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
    /// It declares a document type.
    DocumentType,
    /// Not UTF-8.
    NotUtf8,
    /// Not well-formed XML, or not a GPX document.
    NotGpx(String),
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLarge => f.write_str("the file is larger than 100 MB"),
            Self::TooManyPoints => f.write_str("the file holds more than 100000 points"),
            Self::DocumentType => f.write_str("the file has a document type definition"),
            Self::NotUtf8 => f.write_str("the file is not UTF-8"),
            Self::NotGpx(why) => write!(f, "not a GPX file: {why}"),
        }
    }
}

impl std::error::Error for Refused {}

/// Reads a GPX file.
///
/// # Errors
///
/// When nothing of it can be taken.
pub fn read(_bytes: &[u8]) -> Result<Document, Refused> {
    Err(Refused::NotGpx("not built yet".to_owned()))
}

/// The GPX 1.1 document of these.
pub fn write(_waypoints: &[Item<Waypoint>], _routes: &[Item<Route>]) -> String {
    String::new()
}

#[cfg(test)]
mod tests;
