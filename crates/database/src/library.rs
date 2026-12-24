//! The route and waypoint library, `library.db` (SPEC-0103).

use std::fmt;
use std::path::Path;

use route::gpx;
use route::library::{Id, Invalid, Route, Saved, Waypoint};

/// The file of the library in the data directory.
pub const FILE: &str = "library.db";
/// The whole copy of it.
pub const BACKUP: &str = "library.backup.db";

/// Why an operation was not done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// A field is outside what may be saved.
    Invalid(Invalid),
    /// The saved revision is another one.
    Changed {
        /// The saved one.
        revision: u64,
    },
    /// There is nothing with this id.
    NotFound(Id),
    /// The library cannot be read; it is left as it is.
    Unreadable(String),
    /// The database failed.
    Failed(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(invalid) => invalid.fmt(f),
            Self::Changed { revision } => write!(f, "changed since: it is now revision {revision}"),
            Self::NotFound(id) => write!(f, "nothing has the id {id}"),
            Self::Unreadable(why) => write!(f, "the library cannot be read: {why}"),
            Self::Failed(why) => write!(f, "the library failed: {why}"),
        }
    }
}

impl std::error::Error for Error {}

/// What happens to the route points that came from a waypoint that is replaced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Points {
    /// They take its position and name.
    Move,
    /// They stay as they are.
    Keep,
}

/// A route in a list.
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    /// Its id.
    pub id: Id,
    /// Its revision.
    pub revision: u64,
    /// Its name.
    pub name: String,
    /// How many points it has.
    pub points: usize,
    /// The length of its legs, in metres.
    pub length: f64,
}

/// What an import did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    /// Waypoints added.
    pub waypoints: usize,
    /// Routes added.
    pub routes: usize,
    /// Things that were there already.
    pub present: usize,
    /// Names of things added with a new id because the saved one with their id differs.
    pub renumbered: Vec<String>,
    /// Why each thing was left out.
    pub skipped: Vec<String>,
    /// Tracks, which are not taken.
    pub tracks: usize,
    /// Other elements that are not kept.
    pub dropped: usize,
}

/// The library of one data directory.
#[derive(Debug)]
pub struct Library {}

fn not_built<T>() -> Result<T, Error> {
    Err(Error::Failed("not built yet".to_owned()))
}

impl Library {
    /// Opens the library, making an empty one when there is none.
    ///
    /// # Errors
    ///
    /// When it cannot be read.
    pub fn open(_data: &Path) -> Result<Self, Error> {
        not_built()
    }

    /// The waypoints, in the order they were added.
    ///
    /// # Errors
    ///
    /// When the database fails.
    pub fn waypoints(&self) -> Result<Vec<Saved<Waypoint>>, Error> {
        not_built()
    }

    /// The routes, in the order they were added.
    ///
    /// # Errors
    ///
    /// When the database fails.
    pub fn routes(&self) -> Result<Vec<Summary>, Error> {
        not_built()
    }

    /// One waypoint.
    ///
    /// # Errors
    ///
    /// When there is none with this id.
    pub fn waypoint(&self, _id: &Id) -> Result<Saved<Waypoint>, Error> {
        not_built()
    }

    /// One route.
    ///
    /// # Errors
    ///
    /// When there is none with this id.
    pub fn route(&self, _id: &Id) -> Result<Saved<Route>, Error> {
        not_built()
    }

    /// Saves a new waypoint.
    ///
    /// # Errors
    ///
    /// When a field is not valid.
    pub fn add_waypoint(&mut self, _data: &Waypoint) -> Result<Saved<Waypoint>, Error> {
        not_built()
    }

    /// Saves a new route.
    ///
    /// # Errors
    ///
    /// When a field is not valid.
    pub fn add_route(&mut self, _data: &Route) -> Result<Saved<Route>, Error> {
        not_built()
    }

    /// Replaces a waypoint.
    ///
    /// # Errors
    ///
    /// When `revision` is not the saved one, or a field is not valid.
    pub fn replace_waypoint(
        &mut self,
        _id: &Id,
        _revision: u64,
        _data: &Waypoint,
        _points: Points,
    ) -> Result<Saved<Waypoint>, Error> {
        not_built()
    }

    /// Replaces a route.
    ///
    /// # Errors
    ///
    /// When `revision` is not the saved one, or a field is not valid.
    pub fn replace_route(
        &mut self,
        _id: &Id,
        _revision: u64,
        _data: &Route,
    ) -> Result<Saved<Route>, Error> {
        not_built()
    }

    /// Deletes a waypoint or a route.
    ///
    /// # Errors
    ///
    /// When there is nothing with this id.
    pub fn delete(&mut self, _id: &Id) -> Result<(), Error> {
        not_built()
    }

    /// Adds what a GPX file holds, all of it in one change.
    ///
    /// # Errors
    ///
    /// When the database fails.
    pub fn import(&mut self, _file: &gpx::Document) -> Result<Report, Error> {
        not_built()
    }

    /// The GPX document of the chosen things, or of all when none is chosen.
    ///
    /// # Errors
    ///
    /// When there is nothing with one of the ids.
    pub fn export(&self, _ids: &[Id]) -> Result<String, Error> {
        not_built()
    }

    /// Replaces the copy with the library as it is, if it changed since the last one.
    ///
    /// # Errors
    ///
    /// When the copy cannot be made; the older one stays.
    pub fn backup(&self) -> Result<(), Error> {
        not_built()
    }
}
