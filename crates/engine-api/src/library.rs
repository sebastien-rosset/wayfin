//! Waypoints and routes as a client reads and changes them (SPEC-0103). Their limits and what is
//! computed from them are in the `route` crate. SI units, WGS84.

use geodesy::Distance;

use crate::{FindingKind, LegSet};
use std::fmt;

use geodesy::Position;

use crate::{TimeRefused, Times, When};

/// The largest GPX document that is imported or exported, in bytes.
pub const MAX_GPX_BYTES: usize = 100_000_000;

/// The id of a saved thing: 32 lower-case hexadecimal digits. It never changes.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Id(String);

impl Id {
    /// The id of this text, if it is one.
    pub fn parse(text: &str) -> Option<Self> {
        let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
        (text.len() == 32 && text.bytes().all(hex)).then(|| Self(text.to_owned()))
    }

    /// Its digits.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The path of a leg.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LegMethod {
    /// A constant course.
    #[default]
    Rhumb,
    /// The shortest path.
    GreatCircle,
}

/// The settings of the leg that ends at a route point.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Leg {
    /// Its path.
    pub method: LegMethod,
    /// How near the point counts as arrived, in metres.
    pub arrival_radius: Option<f64>,
    /// How far off the leg is too far, in metres.
    pub cross_track_limit: Option<f64>,
}

/// A link to a page or a file about a thing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Link {
    /// Where it points.
    pub href: String,
    /// What it is called; may be empty.
    pub text: String,
    /// Its media type; may be empty.
    pub kind: String,
}

/// What is kept of a thing for other tools (SPEC-0103). The engine does nothing with it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Extras {
    /// Elevation in metres. Not on a route.
    pub elevation: Option<f64>,
    /// When it was made or seen, in milliseconds since 1970-01-01 UTC. Not on a route.
    pub time: Option<i64>,
    /// The name of its symbol; may be empty. Not on a route.
    pub symbol: String,
    /// Its class, as the user or the tool sorts things; may be empty.
    pub kind: String,
    /// A comment beside the note; may be empty.
    pub comment: String,
    /// The note of a route point; may be empty. A waypoint and a route have their own.
    pub note: String,
    /// Links about it.
    pub links: Vec<Link>,
}

/// What a waypoint holds.
#[derive(Debug, Clone, PartialEq)]
pub struct Waypoint {
    /// Its name.
    pub name: String,
    /// Where it is.
    pub position: Position,
    /// What the user wrote about it.
    pub note: String,
    /// What is kept for other tools.
    pub extras: Extras,
}

/// One point of a route.
#[derive(Debug, Clone, PartialEq)]
pub struct RoutePoint {
    /// Where it is.
    pub position: Position,
    /// Its name; may be empty.
    pub name: String,
    /// The waypoint it came from.
    pub waypoint: Option<Id>,
    /// The leg that ends here. The first point has none.
    pub leg: Leg,
    /// The margins of that leg, where a route check or the router gave them; none for a leg
    /// drawn by hand (SPEC-0203, criterion 14).
    pub margins: Option<LegMargins>,
    /// What is kept for other tools.
    pub extras: Extras,
}

/// The set that a leg is judged by and where it does not keep a wanted margin, as they are kept
/// with a route.
#[derive(Debug, Clone, PartialEq)]
pub struct LegMargins {
    /// The set.
    pub set: LegSet,
    /// What is nearer than wanted, and how near.
    pub warnings: Vec<LegWarning>,
}

/// One warning kept with a leg.
#[derive(Debug, Clone, PartialEq)]
pub struct LegWarning {
    /// What it is; a kind that blocks.
    pub kind: FindingKind,
    /// The place on the leg nearest to it.
    pub position: Position,
    /// How far from the track it is.
    pub distance: Distance,
}

/// What a route holds.
#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    /// Its name.
    pub name: String,
    /// What the user wrote about it.
    pub note: String,
    /// Its points in order.
    pub points: Vec<RoutePoint>,
    /// What is kept for other tools: its class, comment and links.
    pub extras: Extras,
    /// The id of the routing profile it is for (SPEC-0194). The profile may not be there.
    pub profile: Option<String>,
}

/// Where the boat was.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoggedPoint {
    /// Where.
    pub position: Position,
    /// When, in milliseconds since 1970-01-01 UTC; `None` when the engine had no date.
    pub time: Option<i64>,
}

/// What a track holds (SPEC-0166).
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    /// Its name.
    pub name: String,
    /// Its points in order. Nothing is drawn from one segment to the next.
    pub segments: Vec<Vec<LoggedPoint>>,
}

/// Which points of a track to take away (SPEC-0371).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Thinning {
    /// A point this close to the line that stays may go, in metres, 0.1 to 1,000.
    pub tolerance: f64,
    /// Timed points that stay are no farther apart than this many seconds, where the track had
    /// points between them. Not 0.
    pub keep_every: u32,
    /// Only points before this time go, in milliseconds since 1970-01-01 UTC.
    pub before: Option<i64>,
}

/// What thinning a track did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Thinned {
    /// How many points went.
    pub removed: u64,
    /// The revision of the track now.
    pub revision: u64,
}

/// A track in a list.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackSummary {
    /// Its id.
    pub id: Id,
    /// Its revision; points added by the engine do not change it.
    pub revision: u64,
    /// Its name.
    pub name: String,
    /// How many points it has.
    pub points: u64,
    /// The time of its first point that has one.
    pub from: Option<i64>,
    /// The time of its last point that has one.
    pub to: Option<i64>,
    /// Whether the boat is adding to it.
    pub current: bool,
    /// Whether the boat made it, rather than a client adding it.
    pub recorded: bool,
}

/// A thing as it is saved.
#[derive(Debug, Clone, PartialEq)]
pub struct Saved<T> {
    /// Its id.
    pub id: Id,
    /// Counts its changes, from 1.
    pub revision: u64,
    /// What it holds.
    pub data: T,
}

/// The field that is outside what may be saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invalid(pub &'static str);

impl fmt::Display for Invalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "not a valid {}", self.0)
    }
}

impl std::error::Error for Invalid {}

/// Why a route was not cut down against the chart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckedSimplifyError {
    /// What the library's own cutting down says of the request.
    Library(LibraryError),
    /// The chart check could not be done, or was stopped.
    Chart(crate::ChartQueryError),
}

impl fmt::Display for CheckedSimplifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Library(error) => error.fmt(f),
            Self::Chart(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for CheckedSimplifyError {}

/// Why an operation was not done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibraryError {
    /// A time of the request names no instant (SPEC-0293).
    Time(TimeRefused),
    /// A field is outside what may be saved.
    Invalid(Invalid),
    /// The saved revision is another one.
    Changed {
        /// The saved one.
        revision: u64,
    },
    /// There is nothing with this id.
    NotFound(Id),
    /// The file to import is not one that is read; the text says why.
    Refused(String),
    /// The export would be larger than a file that can be imported.
    TooLarge,
    /// The route cannot be cut to as few points as asked.
    CannotFit {
        /// The fewest it can be cut to.
        fewest: usize,
    },
    /// The library cannot be read; it is left as it is.
    Unreadable(String),
    /// The database failed.
    Failed(String),
}

impl fmt::Display for LibraryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Time(why) => why.fmt(f),
            Self::Invalid(invalid) => invalid.fmt(f),
            Self::Changed { revision } => write!(f, "changed since: it is now revision {revision}"),
            Self::NotFound(id) => write!(f, "nothing has the id {id}"),
            Self::Refused(why) => write!(f, "not imported: {why}"),
            Self::TooLarge => f.write_str("too much for one file: export fewer at a time"),
            Self::CannotFit { fewest } => {
                write!(f, "it cannot be cut to fewer than {fewest} points")
            }
            Self::Unreadable(why) => write!(f, "the library cannot be read: {why}"),
            Self::Failed(why) => write!(f, "the library failed: {why}"),
        }
    }
}

impl std::error::Error for LibraryError {}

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
    /// Tracks added.
    pub tracks: usize,
    /// Other elements that are not kept.
    pub dropped: usize,
}

/// The most marks of a [`Simplify`].
pub const MAX_MARKS: usize = 1000;

/// How far a route is to be cut down (SPEC-0175).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fit {
    /// The fewest points that stay within this many metres of the route.
    Within(f64),
    /// At most this many points, at the smallest tolerance found.
    AtMost(usize),
}

/// What is asked of a route with fewer points.
#[derive(Debug, Clone, PartialEq)]
pub struct Simplify {
    /// How far to cut it down.
    pub fit: Fit,
    /// Whether points that have a name or came from a waypoint stay.
    pub keep_named: bool,
    /// Indexes of other points that stay.
    pub keep: Vec<usize>,
    /// Positions that the result passes on the same side as the route does, at most
    /// [`MAX_MARKS`].
    pub marks: Vec<Position>,
}

/// A saved route with fewer points. It is not saved.
#[derive(Debug, Clone, PartialEq)]
pub struct Simplified {
    /// The name and note of the saved route, and the points that stay, unchanged. A new leg is
    /// not checked against the chart.
    pub route: Route,
    /// The revision of the saved route it was made from.
    pub revision: u64,
    /// The index in the saved route of each point that stays.
    pub kept: Vec<usize>,
    /// The tolerance in metres: the one asked for, or the one found for [`Fit::AtMost`].
    pub tolerance: f64,
}

/// A part of the world, in degrees, WGS84 (SPEC-0163). Its edges are part of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    /// Its southern edge, not above `north`.
    pub south: f64,
    /// Its northern edge.
    pub north: f64,
    /// Its western edge; above `east` when the area crosses the 180° meridian.
    pub west: f64,
    /// Its eastern edge. West -180 and east 180 is every longitude.
    pub east: f64,
}

/// A saved thing by name, without what it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    /// Its id.
    pub id: Id,
    /// Its revision. The points of a route are still right while it is the same. Of the current
    /// track they are not: the boat adds points, and may set their time right, without changing
    /// it, so that track is read again as it grows.
    pub revision: u64,
    /// Its name.
    pub name: String,
}

/// What may be drawn in an area (SPEC-0163), each list in the order things were added. Some may
/// turn out to be just outside; none that is inside is left out.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Within {
    /// The waypoints.
    pub waypoints: Vec<Saved<Waypoint>>,
    /// The routes, whose points are read with [`LibraryRead::route`].
    pub routes: Vec<Named>,
    /// The tracks, whose lines are read with [`LibraryRead::track_lines`].
    pub tracks: Vec<Named>,
}

/// The library of one data directory, as far as reading goes (ADR-0003, the read group).
pub trait LibraryRead {
    /// The waypoints, in the order they were added.
    ///
    /// # Errors
    ///
    /// When the library fails.
    fn waypoints(&self) -> Result<Vec<Saved<Waypoint>>, LibraryError>;

    /// The routes, in the order they were added.
    ///
    /// # Errors
    ///
    /// When the library fails.
    fn routes(&self) -> Result<Vec<Summary>, LibraryError>;

    /// One waypoint.
    ///
    /// # Errors
    ///
    /// When there is none with this id.
    fn waypoint(&self, id: &Id) -> Result<Saved<Waypoint>, LibraryError>;

    /// One route.
    ///
    /// # Errors
    ///
    /// When there is none with this id.
    fn route(&self, id: &Id) -> Result<Saved<Route>, LibraryError>;

    /// One route with fewer points, keeping its shape (SPEC-0175). Nothing is saved.
    ///
    /// # Errors
    ///
    /// When there is none with this id, a field of the request is not valid, or it cannot be cut
    /// to as few points as asked.
    fn simplified_route(&self, id: &Id, request: &Simplify) -> Result<Simplified, LibraryError>;

    /// The tracks, in the order they were added.
    ///
    /// # Errors
    ///
    /// When the library fails.
    fn tracks(&self) -> Result<Vec<TrackSummary>, LibraryError>;

    /// One track.
    ///
    /// # Errors
    ///
    /// When there is none with this id.
    fn track(&self, id: &Id) -> Result<Saved<Track>, LibraryError>;

    /// The waypoints, routes and tracks that may be drawn in the area.
    ///
    /// # Errors
    ///
    /// When the area is not one, or the library fails.
    fn within(&self, area: &Area) -> Result<Within, LibraryError>;

    /// The lines to draw of one track in an area: each the points in order of a part of it that
    /// is near, and nothing is drawn from one line to the next. Points that move a line by no
    /// more than `tolerance` metres are left out, though not of the part of the current track
    /// that is still being made; at 0 none is.
    ///
    /// # Errors
    ///
    /// When there is no track with this id, or the area or the tolerance is not one.
    fn track_lines(
        &self,
        id: &Id,
        area: &Area,
        tolerance: f64,
    ) -> Result<Vec<Vec<LoggedPoint>>, LibraryError>;

    /// A route as an IEC 61174 RTZ file (SPEC-0373).
    ///
    /// # Errors
    ///
    /// When `id` is no route, or its route has one point.
    fn export_rtz(&self, id: &Id) -> Result<String, LibraryError>;

    /// The GPX document of the chosen things, or of all waypoints and routes when none is chosen.
    /// Of a track only the points within `times` are written.
    ///
    /// # Errors
    ///
    /// When there is nothing with one of the ids, or the document would be too large to import.
    fn export(&self, ids: &[Id], times: Times<When>) -> Result<String, LibraryError>;
}

/// The operations that change a library (ADR-0003, the change group).
pub trait LibraryChange {
    /// Saves a new waypoint.
    ///
    /// # Errors
    ///
    /// When a field is not valid.
    fn add_waypoint(&mut self, data: &Waypoint) -> Result<Saved<Waypoint>, LibraryError>;

    /// Saves a new route.
    ///
    /// # Errors
    ///
    /// When a field is not valid, or a point names a waypoint that is not saved.
    fn add_route(&mut self, data: &Route) -> Result<Saved<Route>, LibraryError>;

    /// Replaces a waypoint.
    ///
    /// # Errors
    ///
    /// When `revision` is not the saved one, or a field is not valid.
    fn replace_waypoint(
        &mut self,
        id: &Id,
        revision: u64,
        data: &Waypoint,
        points: Points,
    ) -> Result<Saved<Waypoint>, LibraryError>;

    /// Replaces a route.
    ///
    /// # Errors
    ///
    /// When `revision` is not the saved one, or a field is not valid.
    fn replace_route(
        &mut self,
        id: &Id,
        revision: u64,
        data: &Route,
    ) -> Result<Saved<Route>, LibraryError>;

    /// Saves a whole new track.
    ///
    /// # Errors
    ///
    /// When a field is not valid, or it has no point.
    fn add_track(&mut self, data: &Track) -> Result<Saved<Track>, LibraryError>;

    /// Gives a track another name, and says its new revision.
    ///
    /// # Errors
    ///
    /// When `revision` is not the saved one, or the name is not valid.
    fn rename_track(&mut self, id: &Id, revision: u64, name: &str) -> Result<u64, LibraryError>;

    /// Takes away the points of a track that add nothing to its shape (SPEC-0371). They cannot be
    /// brought back.
    ///
    /// # Errors
    ///
    /// When `revision` is not the saved one, or the rule is not valid.
    fn thin_track(
        &mut self,
        id: &Id,
        revision: u64,
        rule: &Thinning,
    ) -> Result<Thinned, LibraryError>;

    /// Ends the current track: the next point of the boat starts a new one. Nothing happens when
    /// there is none.
    ///
    /// # Errors
    ///
    /// When the library fails.
    fn finish_track(&mut self) -> Result<(), LibraryError>;

    /// Deletes a waypoint, a route or a track. Route points that came from a waypoint stay, without the link.
    ///
    /// # Errors
    ///
    /// When there is nothing with this id.
    fn delete(&mut self, id: &Id) -> Result<(), LibraryError>;

    /// Adds what a GPX document holds: the waypoints and routes in one change, then each track
    /// whole.
    ///
    /// # Errors
    ///
    /// When the file is refused, which changes nothing, or the library fails.
    fn import(&mut self, gpx: &[u8]) -> Result<Report, LibraryError>;
}
