//! The values that are kept with the track (SPEC-0167). SI units; times in milliseconds since
//! 1970-01-01 UTC.

use std::fmt;
use std::io;

use crate::{Id, Path, SourceId, TimeRefused, Value, When};

/// A stretch of time, both ends included; an end that is not said is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Times<T = i64> {
    /// Nothing before this.
    pub from: Option<T>,
    /// Nothing after this.
    pub to: Option<T>,
}

// By hand, so that a time needs no default of its own.
impl<T> Default for Times<T> {
    fn default() -> Self {
        Self {
            from: None,
            to: None,
        }
    }
}

impl<T> Times<T> {
    /// The same stretch with each end that is said made by `resolve`, which is told which it is.
    ///
    /// # Errors
    ///
    /// The first that `resolve` gives.
    pub fn try_map<U, E>(
        self,
        mut resolve: impl FnMut(&str, T) -> Result<U, E>,
    ) -> Result<Times<U>, E> {
        Ok(Times {
            from: self.from.map(|from| resolve("from", from)).transpose()?,
            to: self.to.map(|to| resolve("to", to)).transpose()?,
        })
    }
}

impl Times {
    /// Whether this time is in it.
    pub fn holds(self, time: i64) -> bool {
        self.from.is_none_or(|from| time >= from) && self.to.is_none_or(|to| time <= to)
    }

    /// Whether both ends are open.
    pub fn is_open(self) -> bool {
        self == Self::default()
    }
}

/// One value of the own boat, as one source had it.
#[derive(Debug, Clone, PartialEq)]
pub struct Measured {
    /// What it is.
    pub path: Path,
    /// Who reported it.
    pub source: SourceId,
    /// The value.
    pub value: Value,
    /// Whether it was the source that the boat's value came from.
    pub selected: bool,
}

/// The values of one instant.
#[derive(Debug, Clone, PartialEq)]
pub struct Moment {
    /// When.
    pub time: i64,
    /// The values, in the order of their paths.
    pub values: Vec<Measured>,
}

/// Where a part of the values ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    /// The time of the last moment that was given.
    pub time: i64,
    /// Which of the moments of that time it was.
    pub moment: i64,
}

/// Which values are wanted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValuesRequest<T = i64> {
    /// When.
    pub times: Times<T>,
    /// The paths; all when empty.
    pub paths: Vec<Path>,
    /// Where the part before this one ended.
    pub after: Option<Cursor>,
}

// By hand, so that a time needs no default of its own.
impl<T> Default for ValuesRequest<T> {
    fn default() -> Self {
        Self {
            times: Times::default(),
            paths: Vec::new(),
            after: None,
        }
    }
}

/// The most values that one call gives, unless one moment has more.
pub const MAX_VALUES: usize = 10_000;

/// A part of the values that were asked for.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ValuesPage {
    /// The moments, oldest first; none is cut in two.
    pub moments: Vec<Moment>,
    /// What to give as `after` for the rest; `None` when this is all.
    pub next: Option<Cursor>,
}

/// Which values are exported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Exported<T = i64> {
    /// Those of a stretch of time.
    Times(Times<T>),
    /// Those from the first to the last point of a track that the boat made, within the times.
    Track(Id, Times<T>),
}

/// Why values were not given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValuesError {
    /// A time of the request names no instant (SPEC-0293).
    Time(TimeRefused),
    /// There is no track with this id.
    UnknownTrack(Id),
    /// The boat did not make the track, so no values are its own.
    NotMadeByBoat(Id),
    /// The export could not be written out.
    Output(io::ErrorKind),
    /// A file cannot be read; it is left as it is.
    Unreadable(String),
    /// The database failed.
    Failed(String),
}

impl fmt::Display for ValuesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Time(why) => why.fmt(f),
            Self::UnknownTrack(id) => write!(f, "no track has the id {id}"),
            Self::NotMadeByBoat(id) => write!(f, "the boat did not make the track {id}"),
            Self::Output(kind) => write!(f, "the output could not be written: {kind}"),
            Self::Unreadable(why) => write!(f, "the values cannot be read: {why}"),
            Self::Failed(why) => write!(f, "the values failed: {why}"),
        }
    }
}

impl std::error::Error for ValuesError {}

/// The values of one data directory (ADR-0003, the read group).
pub trait KeptValues {
    /// A part of the values, oldest first.
    ///
    /// # Errors
    ///
    /// When they cannot be read.
    fn values(&self, request: &ValuesRequest<When>) -> Result<ValuesPage, ValuesError>;

    /// Writes Signal K deltas, one JSON object a line and one line for each moment, and says how
    /// many lines.
    ///
    /// # Errors
    ///
    /// When there is no such track, or the values cannot be read or written out.
    fn export_deltas(
        &self,
        what: &Exported<When>,
        out: &mut dyn io::Write,
    ) -> Result<u64, ValuesError>;

    /// Writes a track as Velocitek VTK, and says how many points.
    ///
    /// # Errors
    ///
    /// When there is no such track, or it cannot be read or written out.
    fn export_vtk(
        &self,
        track: &Id,
        times: Times<When>,
        out: &mut dyn io::Write,
    ) -> Result<u64, ValuesError>;
}

#[cfg(test)]
mod tests;
