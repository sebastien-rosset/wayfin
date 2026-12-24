//! The track of a summary recording, as GPX (SPEC-0105).

use std::fmt;
use std::io;
use std::time::Duration;

/// Which track is wanted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackRequest {
    /// The id of the recording.
    pub recording: String,
    /// No point before this, in milliseconds since 1970.
    pub from: Option<i64>,
    /// No point after this.
    pub to: Option<i64>,
    /// Points further apart in time than this are in different segments; twice the interval of the
    /// recording when not said.
    pub gap: Option<Duration>,
}

impl Default for TrackRequest {
    /// All of the recording that runs without a document.
    fn default() -> Self {
        Self {
            recording: "default".to_owned(),
            from: None,
            to: None,
            gap: None,
        }
    }
}

/// What was written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrackReport {
    /// How many points.
    pub points: u64,
    /// What could not be read, each with the name of its file.
    pub problems: Vec<String>,
}

/// Why no track, or not all of it, was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrackError {
    /// There is no recording with this id.
    UnknownRecording,
    /// The recording keeps everything, not a summary.
    NotSummary,
    /// No file has columns for the position.
    NoPositionColumns,
    /// No position in the chosen time; with what could not be read.
    NoPosition(Vec<String>),
    /// The document of the recording is wrong, so the gap is not known.
    Document(String),
    /// The track could not be written out.
    Output(io::ErrorKind),
    /// The recorded files could not be listed.
    Failed(String),
}

impl fmt::Display for TrackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownRecording => f.write_str("there is no such recording"),
            Self::NotSummary => f.write_str("the recording is not a summary"),
            Self::NoPositionColumns => f.write_str("the files have no columns for the position"),
            Self::NoPosition(_) => f.write_str("there is no position in this time"),
            Self::Document(why) | Self::Failed(why) => f.write_str(why),
            Self::Output(kind) => write!(f, "the output could not be written: {kind}"),
        }
    }
}

impl std::error::Error for TrackError {}

/// The tracks of one data directory (ADR-0003, the read group).
pub trait Tracks {
    /// Writes the track as a GPX document, point by point as it is read. Nothing is written when
    /// there is no point.
    ///
    /// # Errors
    ///
    /// When there is nothing to write, or `out` cannot be written to.
    fn export_track(
        &self,
        request: &TrackRequest,
        out: &mut dyn io::Write,
    ) -> Result<TrackReport, TrackError>;
}
