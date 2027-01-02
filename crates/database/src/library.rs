//! The route and waypoint library, `library.db` (SPEC-0103).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use engine_api::{
    Area, Extras, Id, Invalid, Leg, LegMargins, LegMethod, LibraryChange, LibraryError,
    LibraryRead, LoggedPoint, Path as Signal, Points, Report, Route, RoutePoint, Saved,
    SavedCourse, SavedRoute, Simplified, Simplify, Summary, Thinned, Thinning, TimeRefused, Times,
    Track, TrackSummary, Waypoint, When, WhenError, Within,
};
use geodesy::Position;
use route::extent::{check_area, check_tolerance};
use route::gpx::{self, Item, PointFix};
use route::library::{
    check_route, check_track, check_track_name, check_waypoint, length, simplified,
};
use route::rtz;
use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};

use crate::store::{self, Store, Unusable};
use crate::values::{self, ValuesStore};

mod extent;
mod long;
mod thin;

use extent::TrackRows;

/// The file of the library in the data directory.
pub const FILE: &str = "library.db";
/// The whole copy of it.
pub const BACKUP: &str = "library.backup.db";

const STORE: Store = Store {
    file: FILE,
    backup: BACKUP,
    version: 10,
    shrinks: false,
    checked: true,
    waits: store::BUSY,
    schema: "
        CREATE TABLE meta(changes INTEGER NOT NULL);
        INSERT INTO meta VALUES (0);
        CREATE TABLE waypoint(
            id TEXT PRIMARY KEY,
            revision INTEGER NOT NULL,
            name TEXT NOT NULL,
            latitude REAL NOT NULL,
            longitude REAL NOT NULL,
            note TEXT NOT NULL,
            extras TEXT);
        CREATE TABLE route(
            id TEXT PRIMARY KEY,
            revision INTEGER NOT NULL,
            name TEXT NOT NULL,
            note TEXT NOT NULL,
            extras TEXT,
            profile TEXT);
        CREATE TABLE route_point(
            route TEXT NOT NULL REFERENCES route(id) ON DELETE CASCADE,
            seq INTEGER NOT NULL,
            latitude REAL NOT NULL,
            longitude REAL NOT NULL,
            name TEXT NOT NULL,
            waypoint TEXT REFERENCES waypoint(id),
            great_circle INTEGER NOT NULL,
            arrival_radius REAL,
            cross_track_limit REAL,
            margins TEXT,
            extras TEXT,
            PRIMARY KEY (route, seq));
        CREATE INDEX route_point_waypoint ON route_point(waypoint);
        CREATE TABLE active_course(
            one INTEGER PRIMARY KEY CHECK (one = 1),
            route TEXT,
            name TEXT,
            revision INTEGER,
            reversed INTEGER,
            point INTEGER NOT NULL,
            latitude REAL NOT NULL,
            longitude REAL NOT NULL,
            arrived INTEGER NOT NULL,
            short INTEGER NOT NULL,
            held INTEGER NOT NULL,
            activated INTEGER);
        CREATE TABLE active_point(
            seq INTEGER PRIMARY KEY,
            latitude REAL NOT NULL,
            longitude REAL NOT NULL,
            name TEXT NOT NULL,
            great_circle INTEGER NOT NULL,
            arrival_radius REAL,
            cross_track_limit REAL,
            margins TEXT,
            extras TEXT);
        CREATE TABLE track(
            -- Never used again, so that a row of `track_point` that was noted stays that point or
            -- none.
            n INTEGER PRIMARY KEY AUTOINCREMENT,
            id TEXT NOT NULL UNIQUE,
            revision INTEGER NOT NULL,
            name TEXT NOT NULL,
            current INTEGER NOT NULL,
            recorded INTEGER NOT NULL,
            -- 0 while it is being added or deleted, when no operation knows of it.
            whole INTEGER NOT NULL);
        CREATE TABLE track_point(
            -- The track's `n` times 2^32, plus where the point is in the track, from 0: one key,
            -- with no other index, to keep a point small.
            id INTEGER PRIMARY KEY,
            segment INTEGER NOT NULL,
            latitude REAL NOT NULL,
            longitude REAL NOT NULL,
            time INTEGER,
            -- The tolerance in metres below which the point is drawn (SPEC-0163); not yet worked
            -- out while its chunk is being made.
            tolerance REAL);
        -- Which thing each box holds part of, and for a line the first and last point of it
        -- (SPEC-0163).
        CREATE TABLE extent(
            id INTEGER PRIMARY KEY,
            waypoint TEXT REFERENCES waypoint(id) ON DELETE CASCADE,
            route TEXT REFERENCES route(id) ON DELETE CASCADE,
            track TEXT REFERENCES track(id) ON DELETE CASCADE,
            first INTEGER,
            last INTEGER);
        CREATE INDEX extent_waypoint ON extent(waypoint);
        CREATE INDEX extent_route ON extent(route);
        CREATE INDEX extent_track ON extent(track, first);
        CREATE VIRTUAL TABLE extent_box USING rtree(id, south, north, west, east);
        CREATE TRIGGER extent_gone AFTER DELETE ON extent BEGIN
            DELETE FROM extent_box WHERE id = old.id;
        END;",
};

/// The library of one data directory.
#[derive(Debug)]
pub struct Library {
    connection: Connection,
    data: PathBuf,
    resolve: Resolve,
}

/// What makes the instant of a time of a request, for the data directory given (SPEC-0293). This
/// crate has no zone rules, so [`Library::open`] takes UTC alone.
pub type Resolve = fn(&Path, &str, When) -> Result<i64, TimeRefused>;

fn utc_alone(_: &Path, what: &str, when: When) -> Result<i64, TimeRefused> {
    match when {
        When::Utc(millis) => Ok(millis),
        _ => Err(TimeRefused {
            what: what.to_owned(),
            why: WhenError::Unavailable("only UTC is taken here".to_owned()),
        }),
    }
}

/// A [`LibraryError`] that the errors of the database turn into by themselves.
struct Failure(LibraryError);

impl From<rusqlite::Error> for Failure {
    fn from(error: rusqlite::Error) -> Self {
        Unusable::from(error).into()
    }
}

impl From<Unusable> for Failure {
    fn from(unusable: Unusable) -> Self {
        Self(match unusable {
            Unusable::Unreadable(why) => LibraryError::Unreadable(why),
            Unusable::Busy(why) | Unusable::Failed(why) => LibraryError::Failed(why),
        })
    }
}

impl From<LibraryError> for Failure {
    fn from(error: LibraryError) -> Self {
        Self(error)
    }
}

impl From<Failure> for LibraryError {
    fn from(failure: Failure) -> Self {
        failure.0
    }
}

/// A saved value that is not what the library writes.
fn damaged(what: &str) -> Failure {
    Failure(LibraryError::Unreadable(format!(
        "a saved {what} is not valid"
    )))
}

fn position(latitude: f64, longitude: f64) -> Result<Position, Failure> {
    Position::from_degrees(latitude, longitude).map_err(|_| damaged("position"))
}

fn id(text: &str) -> Result<Id, Failure> {
    Id::parse(text).ok_or_else(|| damaged("id"))
}

fn new_id(connection: &Connection) -> Result<Id, Failure> {
    let text: String =
        connection.query_row("SELECT lower(hex(randomblob(16)))", [], |row| row.get(0))?;
    id(&text)
}

const WAYPOINT: &str = "SELECT id, revision, name, latitude, longitude, note, extras FROM waypoint";

type WaypointRow = (String, i64, String, f64, f64, String, Option<String>);

fn waypoint_row(row: &Row<'_>) -> rusqlite::Result<WaypointRow> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
        row.get(6)?,
    ))
}

fn saved_waypoint(row: WaypointRow) -> Result<Saved<Waypoint>, Failure> {
    let (key, revision, name, latitude, longitude, note, extras) = row;
    Ok(Saved {
        id: id(&key)?,
        revision: u64::try_from(revision).map_err(|_| damaged("revision"))?,
        data: Waypoint {
            name,
            position: position(latitude, longitude)?,
            note,
            extras: of_column(extras)?,
        },
    })
}

fn find_waypoint(connection: &Connection, key: &Id) -> Result<Option<Saved<Waypoint>>, Failure> {
    connection
        .query_row(
            &format!("{WAYPOINT} WHERE id = ?1"),
            [key.as_str()],
            waypoint_row,
        )
        .optional()?
        .map(saved_waypoint)
        .transpose()
}

fn all_waypoints(connection: &Connection) -> Result<Vec<Saved<Waypoint>>, Failure> {
    let mut statement = connection.prepare(&format!("{WAYPOINT} ORDER BY rowid"))?;
    let rows = statement.query_map([], waypoint_row)?;
    rows.map(|row| saved_waypoint(row?)).collect()
}

/// What is kept for other tools, from its column.
fn of_column(column: Option<String>) -> Result<Extras, Failure> {
    column.map_or(Ok(Extras::default()), |text| {
        route::extras::decode(&text).ok_or_else(|| damaged("kept field"))
    })
}

/// The margins kept with a leg, from their column.
fn kept(column: Option<String>) -> Result<Option<LegMargins>, Failure> {
    column
        .map(|text| route::margins::decode(&text).ok_or_else(|| damaged("leg margins")))
        .transpose()
}

fn points(connection: &Connection, route: &Id) -> Result<Vec<RoutePoint>, Failure> {
    let mut statement = connection.prepare(
        "SELECT latitude, longitude, name, waypoint, great_circle, arrival_radius, cross_track_limit,
             margins, extras
         FROM route_point WHERE route = ?1 ORDER BY seq",
    )?;
    let mut rows = statement.query([route.as_str()])?;
    let mut found = Vec::new();
    while let Some(row) = rows.next()? {
        let waypoint: Option<String> = row.get(3)?;
        found.push(RoutePoint {
            position: position(row.get(0)?, row.get(1)?)?,
            name: row.get(2)?,
            waypoint: waypoint.as_deref().map(id).transpose()?,
            leg: Leg {
                method: if row.get(4)? {
                    LegMethod::GreatCircle
                } else {
                    LegMethod::Rhumb
                },
                arrival_radius: row.get(5)?,
                cross_track_limit: row.get(6)?,
            },
            margins: kept(row.get(7)?)?,
            extras: of_column(row.get(8)?)?,
        });
    }
    Ok(found)
}

/// The revision, name, note, kept fields and profile of a route.
type RouteRow = (i64, String, String, Option<String>, Option<String>);

fn find_route(connection: &Connection, key: &Id) -> Result<Option<Saved<Route>>, Failure> {
    let found: Option<RouteRow> = connection
        .query_row(
            "SELECT revision, name, note, extras, profile FROM route WHERE id = ?1",
            [key.as_str()],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            },
        )
        .optional()?;
    let Some((revision, name, note, extras, profile)) = found else {
        return Ok(None);
    };
    Ok(Some(Saved {
        id: key.clone(),
        revision: u64::try_from(revision).map_err(|_| damaged("revision"))?,
        data: Route {
            profile,
            name,
            note,
            points: points(connection, key)?,
            extras: of_column(extras)?,
        },
    }))
}

/// The ids of the routes, in the order they were added.
fn route_ids(connection: &Connection) -> Result<Vec<Id>, Failure> {
    let mut statement = connection.prepare("SELECT id FROM route ORDER BY rowid")?;
    let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
    rows.map(|row| id(&row?)).collect()
}

fn insert_waypoint(change: &Transaction<'_>, key: &Id, data: &Waypoint) -> Result<(), Failure> {
    change.execute(
        "INSERT INTO waypoint VALUES (?1, 1, ?2, ?3, ?4, ?5, ?6)",
        params![
            key.as_str(),
            data.name,
            data.position.latitude_degrees(),
            data.position.longitude_degrees(),
            data.note,
            route::extras::encode(&data.extras)
        ],
    )?;
    extent::waypoint(change, key, data.position)
}

fn insert_points(change: &Transaction<'_>, route: &Id, data: &Route) -> Result<(), Failure> {
    let mut insert = change
        .prepare("INSERT INTO route_point VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)")?;
    let mut known = change.prepare("SELECT 1 FROM waypoint WHERE id = ?1")?;
    for (seq, point) in (0i64..).zip(&data.points) {
        if let Some(waypoint) = &point.waypoint
            && !known.exists([waypoint.as_str()])?
        {
            return Err(LibraryError::Invalid(Invalid("waypoint")).into());
        }
        insert.execute(params![
            route.as_str(),
            seq,
            point.position.latitude_degrees(),
            point.position.longitude_degrees(),
            point.name,
            point.waypoint.as_ref().map(Id::as_str),
            point.leg.method == LegMethod::GreatCircle,
            point.leg.arrival_radius,
            point.leg.cross_track_limit,
            point.margins.as_ref().map(route::margins::encode),
            route::extras::encode(&point.extras),
        ])?;
    }
    extent::route(change, route, &data.points)
}

fn insert_route(change: &Transaction<'_>, key: &Id, data: &Route) -> Result<(), Failure> {
    change.execute(
        "INSERT INTO route VALUES (?1, 1, ?2, ?3, ?4, ?5)",
        params![
            key.as_str(),
            data.name,
            data.note,
            route::extras::encode(&data.extras),
            data.profile
        ],
    )?;
    insert_points(change, key, data)
}

fn saved_course(connection: &Connection) -> Result<Option<SavedCourse>, Failure> {
    let mut statement = connection.prepare(
        "SELECT route, name, revision, reversed, point, latitude, longitude, arrived, short, held,
             activated
         FROM active_course",
    )?;
    let mut rows = statement.query([])?;
    let Some(row) = rows.next()? else {
        return Ok(None);
    };
    let route: Option<String> = row.get(0)?;
    let route = match route {
        Some(key) => Some(SavedRoute {
            id: id(&key)?,
            name: row.get(1)?,
            revision: u64::from(row.get::<_, u32>(2)?),
            reversed: row.get(3)?,
            activated: row.get(10)?,
        }),
        None => None,
    };
    let mut listed = connection.prepare(
        "SELECT latitude, longitude, name, great_circle, arrival_radius,
             cross_track_limit, margins, extras
         FROM active_point ORDER BY seq",
    )?;
    let mut points = Vec::new();
    let mut found = listed.query([])?;
    while let Some(point) = found.next()? {
        points.push(RoutePoint {
            position: position(point.get(0)?, point.get(1)?)?,
            name: point.get(2)?,
            waypoint: None,
            leg: Leg {
                method: if point.get(3)? {
                    LegMethod::GreatCircle
                } else {
                    LegMethod::Rhumb
                },
                arrival_radius: point.get(4)?,
                cross_track_limit: point.get(5)?,
            },
            margins: kept(point.get(6)?)?,
            extras: of_column(point.get(7)?)?,
        });
    }
    let index = usize::try_from(row.get::<_, u32>(4)?).map_err(|_| damaged("active course"))?;
    if index >= points.len() {
        return Err(damaged("active course"));
    }
    Ok(Some(SavedCourse {
        points,
        route,
        index,
        leg_start: position(row.get(5)?, row.get(6)?)?,
        arrived: row.get(7)?,
        short: row.get(8)?,
        held: row.get(9)?,
    }))
}

fn save_course(change: &Transaction<'_>, course: Option<&SavedCourse>) -> Result<(), Failure> {
    change.execute("DELETE FROM active_course", [])?;
    change.execute("DELETE FROM active_point", [])?;
    let Some(course) = course else {
        return Ok(());
    };
    let route = course.route.as_ref();
    change.execute(
        "INSERT INTO active_course VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            route.map(|route| route.id.as_str()),
            route.map(|route| &route.name),
            route.map(|route| u32::try_from(route.revision).unwrap_or(u32::MAX)),
            route.map(|route| route.reversed),
            u32::try_from(course.index).unwrap_or(u32::MAX),
            course.leg_start.latitude_degrees(),
            course.leg_start.longitude_degrees(),
            course.arrived,
            course.short,
            course.held,
            route.and_then(|route| route.activated),
        ],
    )?;
    let mut insert =
        change.prepare("INSERT INTO active_point VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)")?;
    for (seq, point) in (0i64..).zip(&course.points) {
        insert.execute(params![
            seq,
            point.position.latitude_degrees(),
            point.position.longitude_degrees(),
            point.name,
            point.leg.method == LegMethod::GreatCircle,
            point.leg.arrival_radius,
            point.leg.cross_track_limit,
            point.margins.as_ref().map(route::margins::encode),
            route::extras::encode(&point.extras),
        ])?;
    }
    Ok(())
}

// --- Tracks (SPEC-0166) -------------------------------------------------------------------------

fn summaries(connection: &Connection) -> Result<Vec<TrackSummary>, Failure> {
    let mut statement = connection.prepare(
        "SELECT id, revision, name, current,
         (SELECT count(*) FROM track_point
          WHERE id BETWEEN (n << 32) AND (n << 32 | 0xFFFFFFFF)),
         (SELECT time FROM track_point
          WHERE id BETWEEN (n << 32) AND (n << 32 | 0xFFFFFFFF) AND time IS NOT NULL
          ORDER BY id LIMIT 1),
         (SELECT time FROM track_point
          WHERE id BETWEEN (n << 32) AND (n << 32 | 0xFFFFFFFF) AND time IS NOT NULL
          ORDER BY id DESC LIMIT 1),
         recorded
         FROM (SELECT * FROM track WHERE whole) ORDER BY n",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, i64>(1)?,
            row.get(2)?,
            row.get(3)?,
            row.get::<_, i64>(4)?,
            row.get(5)?,
            row.get(6)?,
            row.get(7)?,
        ))
    })?;
    let mut found = Vec::new();
    for row in rows {
        let (key, revision, name, current, points, from, to, recorded) = row?;
        found.push(TrackSummary {
            id: id(&key)?,
            revision: u64::try_from(revision).map_err(|_| damaged("revision"))?,
            name,
            points: u64::try_from(points).map_err(|_| damaged("track"))?,
            from,
            to,
            current,
            recorded,
        });
    }
    Ok(found)
}

fn find_track(connection: &Connection, key: &Id) -> Result<Option<Saved<Track>>, Failure> {
    let found: Option<(i64, String, i64)> = connection
        .query_row(
            "SELECT revision, name, n FROM track WHERE id = ?1 AND whole",
            [key.as_str()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((revision, name, n)) = found else {
        return Ok(None);
    };
    let mut statement = connection.prepare(
        "SELECT segment, latitude, longitude, time FROM track_point
         WHERE id BETWEEN ?1 AND ?2 ORDER BY id",
    )?;
    let rows = statement.query_map(TrackRows::new(key.as_str(), n).rows(), |row| {
        Ok((row.get::<_, i64>(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
    })?;
    let mut segments: Vec<Vec<LoggedPoint>> = Vec::new();
    let mut last = None;
    for row in rows {
        let (segment, latitude, longitude, time) = row?;
        if last != Some(segment) {
            segments.push(Vec::new());
            last = Some(segment);
        }
        let point = LoggedPoint {
            position: position(latitude, longitude)?,
            time,
        };
        if let Some(points) = segments.last_mut() {
            points.push(point);
        }
    }
    Ok(Some(Saved {
        id: key.clone(),
        revision: u64::try_from(revision).map_err(|_| damaged("revision"))?,
        data: Track { name, segments },
    }))
}

/// Adds a track with no point, and gives its `n`. It is whole when it is the boat's, which grows a
/// point at a time.
fn insert_track(
    change: &Transaction<'_>,
    key: &Id,
    name: &str,
    current: bool,
    recorded: bool,
) -> Result<i64, Failure> {
    change.execute(
        "INSERT INTO track (id, revision, name, current, recorded, whole)
         VALUES (?1, 1, ?2, ?3, ?4, ?3)",
        params![key.as_str(), name, current, recorded],
    )?;
    Ok(change.last_insert_rowid())
}

/// The name of a track that the boat starts.
fn new_name(time: Option<i64>) -> String {
    let day = time.map(engine_api::utc_text);
    match day.as_deref().and_then(|text| text.get(..10)) {
        Some(date) => format!("Track {date}"),
        None => "Track".to_owned(),
    }
}

/// What the kept values say of the positions of a track, by the time of the point (SPEC-0179).
/// Nothing when they cannot be read, whatever the reason: the track is exported all the same, and
/// an engine that records says what is wrong with the file.
fn fixes(store: &ValuesStore, track: &Track) -> BTreeMap<i64, PointFix> {
    let wanted: BTreeSet<i64> = track
        .segments
        .iter()
        .flatten()
        .filter_map(|point| point.time)
        .collect();
    let mut found = BTreeMap::new();
    let (Some(&first), Some(&last)) = (wanted.first(), wanted.last()) else {
        return found;
    };
    let paths: Vec<Signal> = gpx::FIX_PATHS
        .iter()
        .chain(&gpx::VALUE_PATHS)
        .filter_map(|path| Signal::new(path).ok())
        .collect();
    let times = Times {
        from: Some(first),
        to: Some(last),
    };
    let read = store.each(times, &paths, None, |_, moment| {
        if wanted.contains(&moment.time) {
            found
                .entry(moment.time)
                .or_insert_with(|| PointFix::of(&moment.values));
        }
        Ok(true)
    });
    if read.is_err() {
        found.clear();
    }
    found
}

/// The points of a track within the times, without the segments that have none.
fn within(mut track: Track, times: Times) -> Track {
    if !times.is_open() {
        for segment in &mut track.segments {
            segment.retain(|point| point.time.is_some_and(|time| times.holds(time)));
        }
        track.segments.retain(|segment| !segment.is_empty());
    }
    track
}

/// Adds a point to the current track, which is made when there is none.
fn log(change: &Transaction<'_>, point: &LoggedPoint, new_segment: bool) -> Result<i64, Failure> {
    let current: Option<(String, i64)> = change
        .query_row("SELECT id, n FROM track WHERE current LIMIT 1", [], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .optional()?;
    let (track, n) = match current {
        Some(track) => track,
        None => {
            let key = new_id(change)?;
            let n = insert_track(change, &key, &new_name(point.time), true, true)?;
            (key.as_str().to_owned(), n)
        }
    };
    let line = TrackRows::new(&track, n);
    let last: Option<(i64, i64)> = change
        .query_row(
            "SELECT id, segment FROM track_point WHERE id BETWEEN ?1 AND ?2
             ORDER BY id DESC LIMIT 1",
            line.rows(),
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let (seq, segment) = last.map_or((0, 0), |(row, segment)| {
        (line.seq(row) + 1, segment + i64::from(new_segment))
    });
    let row = line.row(seq);
    change.execute(
        "INSERT INTO track_point (id, segment, latitude, longitude, time)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            row,
            segment,
            point.position.latitude_degrees(),
            point.position.longitude_degrees(),
            point.time
        ],
    )?;
    extent::grow(change, &line, seq, new_segment)?;
    Ok(row)
}

/// That the saved revision is the one the caller saw.
fn seen(revision: u64, saved: u64) -> Result<(), Failure> {
    (revision == saved)
        .then_some(())
        .ok_or(Failure(LibraryError::Changed { revision: saved }))
}

/// Raises the revision of every route with a point that came from the waypoint.
fn touch_routes(change: &Transaction<'_>, waypoint: &Id) -> Result<(), Failure> {
    change.execute(
        "UPDATE route SET revision = revision + 1
         WHERE id IN (SELECT route FROM route_point WHERE waypoint = ?1)",
        [waypoint.as_str()],
    )?;
    Ok(())
}

/// Whether a waypoint or a route has the id: they share the ids, so that one names one thing.
fn taken(connection: &Connection, key: &Id) -> Result<bool, Failure> {
    Ok(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM waypoint WHERE id = ?1)
             OR EXISTS(SELECT 1 FROM route WHERE id = ?1)
             OR EXISTS(SELECT 1 FROM track WHERE id = ?1)",
        [key.as_str()],
        |row| row.get(0),
    )?)
}

/// What a waypoint holds, as a key.
fn fields(data: &Waypoint) -> (String, u64, u64, String, Option<String>) {
    (
        data.name.clone(),
        data.position.latitude_degrees().to_bits(),
        data.position.longitude_degrees().to_bits(),
        data.note.clone(),
        route::extras::encode(&data.extras),
    )
}

/// The id a thing of a file is added with: its own, unless something else has it.
fn id_for(
    change: &Transaction<'_>,
    of_file: Option<&Id>,
    name: &str,
    report: &mut Report,
) -> Result<Id, Failure> {
    let Some(key) = of_file else {
        return new_id(change);
    };
    if !taken(change, key)? {
        return Ok(key.clone());
    }
    report.renumbered.push(name.to_owned());
    new_id(change)
}

/// Adds the waypoints of a file. Returns the id that each id of the file stands for here.
fn import_waypoints(
    change: &Transaction<'_>,
    items: &[Item<Waypoint>],
    report: &mut Report,
) -> Result<HashMap<Id, Id>, Failure> {
    let mut by_id = HashMap::new();
    let mut by_fields = HashMap::new();
    for saved in all_waypoints(change)? {
        by_fields.insert(fields(&saved.data), saved.id.clone());
        by_id.insert(saved.id, saved.data);
    }
    let mut map = HashMap::new();
    for item in items {
        // With an id of its own that no saved one has, a waypoint is itself, whatever it looks like.
        let same = match &item.id {
            Some(key) if !by_id.contains_key(key) && !taken(change, key)? => None,
            Some(key) if by_id.get(key) == Some(&item.data) => Some(key.clone()),
            _ => by_fields.get(&fields(&item.data)).cloned(),
        };
        let key = if let Some(found) = same {
            report.present += 1;
            found
        } else {
            let key = id_for(change, item.id.as_ref(), &item.data.name, report)?;
            insert_waypoint(change, &key, &item.data)?;
            report.waypoints += 1;
            by_fields.insert(fields(&item.data), key.clone());
            by_id.insert(key.clone(), item.data.clone());
            key
        };
        if let Some(of_file) = &item.id {
            map.insert(of_file.clone(), key);
        }
    }
    Ok(map)
}

fn import_routes(
    change: &Transaction<'_>,
    items: &[Item<Route>],
    waypoints: &HashMap<Id, Id>,
    report: &mut Report,
) -> Result<(), Failure> {
    // By id, and by all that they hold written out, which is exact.
    let mut by_id = HashMap::new();
    let mut by_fields = HashSet::new();
    for key in route_ids(change)? {
        if let Some(saved) = find_route(change, &key)? {
            by_fields.insert(format!("{:?}", saved.data));
            by_id.insert(saved.id, saved.data);
        }
    }
    for item in items {
        let mut data = item.data.clone();
        for point in &mut data.points {
            if let Some(link) = point.waypoint.take() {
                point.waypoint = match waypoints.get(&link) {
                    Some(here) => Some(here.clone()),
                    None => find_waypoint(change, &link)?.map(|w| w.id),
                };
            }
        }
        // With an id of its own that nothing saved has, a route is itself, whatever it looks like.
        let same = match &item.id {
            Some(key) if !by_id.contains_key(key) && !taken(change, key)? => false,
            Some(key) if by_id.get(key) == Some(&data) => true,
            _ => by_fields.contains(&format!("{data:?}")),
        };
        if same {
            report.present += 1;
            continue;
        }
        let key = id_for(change, item.id.as_ref(), &data.name, report)?;
        insert_route(change, &key, &data)?;
        report.routes += 1;
        by_fields.insert(format!("{data:?}"));
        by_id.insert(key, data);
    }
    Ok(())
}

impl Library {
    /// Opens the library, making an empty one when there is none, and copies it if it changed since
    /// the last copy. A copy that cannot be made does not stop it being used.
    ///
    /// # Errors
    ///
    /// When it cannot be read.
    pub fn open(data: &Path) -> Result<Self, LibraryError> {
        let library = Self {
            connection: store::open(data, &STORE).map_err(Failure::from)?,
            data: data.to_owned(),
            resolve: utc_alone,
        };
        let _ = library.backup();
        Ok(library)
    }

    /// The same library, resolving the times of a request with `resolve`.
    #[must_use]
    pub fn with_times(mut self, resolve: Resolve) -> Self {
        self.resolve = resolve;
        self
    }

    /// The active course that was saved (SPEC-0143).
    ///
    /// # Errors
    ///
    /// The library cannot be read.
    pub fn active_course(&self) -> Result<Option<SavedCourse>, LibraryError> {
        saved_course(&self.connection).map_err(LibraryError::from)
    }

    /// Saves the active course, or that there is none.
    ///
    /// # Errors
    ///
    /// The library cannot be written.
    pub fn set_active_course(&mut self, course: Option<&SavedCourse>) -> Result<(), LibraryError> {
        store::change(&mut self.connection, |change| save_course(change, course))
            .map_err(LibraryError::from)
    }

    /// Adds where the boat is to the current track, in a new segment if asked; a track is made
    /// when there is none (SPEC-0166). Says which row the point is.
    ///
    /// # Errors
    ///
    /// The library cannot be written.
    pub fn log_point(
        &mut self,
        point: &LoggedPoint,
        new_segment: bool,
    ) -> Result<i64, LibraryError> {
        store::change(&mut self.connection, |change| {
            log(change, point, new_segment)
        })
        .map_err(LibraryError::from)
    }

    /// Moves the time of the points the boat added from row `first` to row `last` by `shift`
    /// milliseconds (SPEC-0167).
    ///
    /// # Errors
    ///
    /// The library cannot be written.
    pub fn retime_points(&mut self, first: i64, last: i64, shift: i64) -> Result<(), LibraryError> {
        store::change(&mut self.connection, |change| -> Result<_, Failure> {
            change.execute(
                "UPDATE track_point SET time = time + ?3 WHERE id BETWEEN ?1 AND ?2
                 AND (id >> 32) IN (SELECT n FROM track WHERE recorded)",
                [first, last, shift],
            )?;
            Ok(())
        })
        .map_err(LibraryError::from)
    }

    /// [`LibraryChange::add_track`], written in parts so that other writers get in between them.
    /// After each part but the last, `between` is called with the number of points written so far.
    ///
    /// # Errors
    ///
    /// As `add_track`.
    pub fn add_track_in_steps(
        &mut self,
        data: &Track,
        between: &mut dyn FnMut(u64),
    ) -> Result<Saved<Track>, LibraryError> {
        check_track(data).map_err(LibraryError::Invalid)?;
        let id = long::add(&mut self.connection, &self.data, data, None, between)?;
        Ok(Saved {
            id,
            revision: 1,
            data: data.clone(),
        })
    }

    /// [`LibraryChange::delete`], which takes a long track away in parts. After each part but the
    /// last, `between` is called with the number of points removed so far.
    ///
    /// # Errors
    ///
    /// As `delete`.
    pub fn delete_in_steps(
        &mut self,
        id: &Id,
        between: &mut dyn FnMut(u64),
    ) -> Result<(), LibraryError> {
        if long::delete(&mut self.connection, &self.data, id, between)? {
            return Ok(());
        }
        Ok(store::change(
            &mut self.connection,
            |change| -> Result<_, Failure> {
                if change.execute("DELETE FROM route WHERE id = ?1", [id.as_str()])? > 0 {
                    return Ok(());
                }
                touch_routes(change, id)?;
                change.execute(
                    "UPDATE route_point SET waypoint = NULL WHERE waypoint = ?1",
                    [id.as_str()],
                )?;
                if change.execute("DELETE FROM waypoint WHERE id = ?1", [id.as_str()])? == 0 {
                    return Err(LibraryError::NotFound(id.clone()).into());
                }
                Ok(())
            },
        )?)
    }

    /// Removes what an add or a delete of a track left when its process ended. No client sees it
    /// either way; this gives back the room.
    ///
    /// # Errors
    ///
    /// The library cannot be written.
    pub fn tidy(&mut self) -> Result<(), LibraryError> {
        self.tidy_while(&mut || true)
    }

    /// [`Library::tidy`], which stops between two parts once `go_on` says no. A later one takes up
    /// what is left.
    ///
    /// # Errors
    ///
    /// The library cannot be written.
    pub fn tidy_while(&mut self, go_on: &mut dyn FnMut() -> bool) -> Result<(), LibraryError> {
        Ok(long::tidy(&mut self.connection, &self.data, go_on)?)
    }

    /// Replaces the copy with the library as it is, if it changed since the last one.
    ///
    /// # Errors
    ///
    /// When the copy cannot be made; the older one stays.
    pub fn backup(&self) -> Result<(), LibraryError> {
        Ok(store::copy(&self.connection, &self.data, &STORE).map_err(Failure::from)?)
    }
}

impl Library {
    /// Adds the tracks of a file that are not saved already, each whole.
    fn import_tracks(
        &mut self,
        items: Vec<Item<Track>>,
        report: &mut Report,
    ) -> Result<(), LibraryError> {
        for item in items {
            if self.saved_already(&item)? {
                report.present += 1;
                continue;
            }
            // Its own id, unless something else has it.
            let id = match &item.id {
                Some(id) if !taken(&self.connection, id)? => Some(id.clone()),
                Some(_) => {
                    report.renumbered.push(item.data.name.clone());
                    None
                }
                None => None,
            };
            long::add(
                &mut self.connection,
                &self.data,
                &item.data,
                id,
                &mut |_| {},
            )?;
            report.tracks += 1;
        }
        Ok(())
    }

    /// Whether the track of a file is one that is saved.
    fn saved_already(&self, item: &Item<Track>) -> Result<bool, LibraryError> {
        let points = item.data.segments.iter().map(Vec::len).sum::<usize>() as u64;
        // With an id of its own that nothing saved has, it is itself, whatever it looks like. One
        // whose id something else has was added under another, and is looked for by what it holds.
        let by_looks = match &item.id {
            Some(id) => taken(&self.connection, id)?,
            None => true,
        };
        for saved in summaries(&self.connection)? {
            let by_id = item.id.as_ref() == Some(&saved.id);
            let by_content = by_looks && saved.name == item.data.name;
            if (by_id || by_content)
                && saved.points == points
                && find_track(&self.connection, &saved.id)?.is_some_and(|t| t.data == item.data)
            {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// An export with tracks, unless it is larger than the largest file that the import reads.
fn fitting(text: String, limit: usize) -> Result<String, LibraryError> {
    if text.len() > limit {
        return Err(LibraryError::TooLarge);
    }
    Ok(text)
}

impl LibraryRead for Library {
    fn waypoints(&self) -> Result<Vec<Saved<Waypoint>>, LibraryError> {
        Ok(all_waypoints(&self.connection)?)
    }

    fn routes(&self) -> Result<Vec<Summary>, LibraryError> {
        // One view of the database, whatever another process writes meanwhile.
        let read = self
            .connection
            .unchecked_transaction()
            .map_err(Failure::from)?;
        let mut found = Vec::new();
        for key in route_ids(&read)? {
            if let Some(route) = find_route(&read, &key)? {
                found.push(Summary {
                    id: route.id,
                    revision: route.revision,
                    points: route.data.points.len(),
                    length: length(&route.data),
                    name: route.data.name,
                });
            }
        }
        Ok(found)
    }

    fn waypoint(&self, id: &Id) -> Result<Saved<Waypoint>, LibraryError> {
        find_waypoint(&self.connection, id)?.ok_or_else(|| LibraryError::NotFound(id.clone()))
    }

    fn route(&self, id: &Id) -> Result<Saved<Route>, LibraryError> {
        let read = self
            .connection
            .unchecked_transaction()
            .map_err(Failure::from)?;
        find_route(&read, id)?.ok_or_else(|| LibraryError::NotFound(id.clone()))
    }

    fn simplified_route(&self, id: &Id, request: &Simplify) -> Result<Simplified, LibraryError> {
        simplified(&self.route(id)?, request)
    }

    fn tracks(&self) -> Result<Vec<TrackSummary>, LibraryError> {
        Ok(summaries(&self.connection)?)
    }

    fn track(&self, id: &Id) -> Result<Saved<Track>, LibraryError> {
        let read = self
            .connection
            .unchecked_transaction()
            .map_err(Failure::from)?;
        find_track(&read, id)?.ok_or_else(|| LibraryError::NotFound(id.clone()))
    }

    fn within(&self, area: &Area) -> Result<Within, LibraryError> {
        check_area(area).map_err(LibraryError::Invalid)?;
        let read = self
            .connection
            .unchecked_transaction()
            .map_err(Failure::from)?;
        Ok(extent::within(&read, area)?)
    }

    fn track_lines(
        &self,
        id: &Id,
        area: &Area,
        tolerance: f64,
    ) -> Result<Vec<Vec<LoggedPoint>>, LibraryError> {
        check_area(area).map_err(LibraryError::Invalid)?;
        check_tolerance(tolerance).map_err(LibraryError::Invalid)?;
        let read = self
            .connection
            .unchecked_transaction()
            .map_err(Failure::from)?;
        Ok(extent::track_lines(&read, id, area, tolerance)?)
    }

    fn export_rtz(&self, id: &Id) -> Result<String, LibraryError> {
        let route =
            find_route(&self.connection, id)?.ok_or_else(|| LibraryError::NotFound(id.clone()))?;
        if route.data.points.len() < 2 {
            return Err(LibraryError::Refused(
                "an RTZ route has two points or more".to_owned(),
            ));
        }
        Ok(rtz::write(&route.data))
    }

    fn export(&self, ids: &[Id], times: Times<When>) -> Result<String, LibraryError> {
        let times = times
            .try_map(|what, when| (self.resolve)(&self.data, what, when))
            .map_err(LibraryError::Time)?;
        let read = self
            .connection
            .unchecked_transaction()
            .map_err(Failure::from)?;
        let (mut waypoints, mut routes) = (Vec::new(), Vec::new());
        let mut tracks = Vec::new();
        if ids.is_empty() {
            waypoints = all_waypoints(&read)?;
            for key in route_ids(&read)? {
                routes.extend(find_route(&read, &key)?);
            }
        }
        for key in ids {
            if let Some(waypoint) = find_waypoint(&read, key)? {
                waypoints.push(waypoint);
            } else if let Some(route) = find_route(&read, key)? {
                routes.push(route);
            } else {
                tracks.push(
                    find_track(&read, key)?.ok_or_else(|| LibraryError::NotFound(key.clone()))?,
                );
            }
        }
        // Whatever is exported can be imported again.
        let points = waypoints.len() + routes.iter().map(|r| r.data.points.len()).sum::<usize>();
        if points > gpx::MAX_FILE_POINTS || tracks.len() > gpx::MAX_FILE_TRACKS {
            return Err(LibraryError::TooLarge);
        }
        let text = gpx::write(
            &waypoints
                .into_iter()
                .map(|w| Item {
                    id: Some(w.id),
                    data: w.data,
                })
                .collect::<Vec<_>>(),
            &routes
                .into_iter()
                .map(|r| Item {
                    id: Some(r.id),
                    data: r.data,
                })
                .collect::<Vec<_>>(),
        );
        if text.len() > gpx::MAX_BYTES {
            return Err(LibraryError::TooLarge);
        }
        let mut with_fixes = Vec::with_capacity(tracks.len());
        // Opened once, and only for a track of the boat: opening checks the whole file.
        let mut values: Option<Option<ValuesStore>> = None;
        for saved in tracks {
            let made_by_boat: bool = read
                .query_row(
                    "SELECT recorded FROM track WHERE id = ?1",
                    [saved.id.as_str()],
                    |row| row.get(0),
                )
                .map_err(Failure::from)?;
            let track = Item {
                id: Some(saved.id),
                data: within(saved.data, times),
            };
            // The values that are kept are the boat's own, so no other track has them.
            let store = if made_by_boat {
                values
                    .get_or_insert_with(|| {
                        let kept = self.data.join(values::FILE).exists();
                        kept.then(|| ValuesStore::open(&self.data).ok()).flatten()
                    })
                    .as_ref()
            } else {
                None
            };
            let fixes = store.map_or_else(BTreeMap::new, |store| fixes(store, &track.data));
            with_fixes.push((track, fixes));
        }
        fitting(gpx::with_tracks(text, &with_fixes), gpx::MAX_BYTES)
    }
}

impl LibraryChange for Library {
    fn add_waypoint(&mut self, data: &Waypoint) -> Result<Saved<Waypoint>, LibraryError> {
        check_waypoint(data).map_err(LibraryError::Invalid)?;
        Ok(store::change(
            &mut self.connection,
            |change| -> Result<_, Failure> {
                let id = new_id(change)?;
                insert_waypoint(change, &id, data)?;
                Ok(Saved {
                    id,
                    revision: 1,
                    data: data.clone(),
                })
            },
        )?)
    }

    fn add_route(&mut self, data: &Route) -> Result<Saved<Route>, LibraryError> {
        check_route(data).map_err(LibraryError::Invalid)?;
        Ok(store::change(
            &mut self.connection,
            |change| -> Result<_, Failure> {
                let id = new_id(change)?;
                insert_route(change, &id, data)?;
                Ok(Saved {
                    id,
                    revision: 1,
                    data: data.clone(),
                })
            },
        )?)
    }

    fn replace_waypoint(
        &mut self,
        id: &Id,
        revision: u64,
        data: &Waypoint,
        points: Points,
    ) -> Result<Saved<Waypoint>, LibraryError> {
        check_waypoint(data).map_err(LibraryError::Invalid)?;
        Ok(store::change(
            &mut self.connection,
            |change| -> Result<_, Failure> {
                let saved =
                    find_waypoint(change, id)?.ok_or_else(|| LibraryError::NotFound(id.clone()))?;
                seen(revision, saved.revision)?;
                let (latitude, longitude) = (
                    data.position.latitude_degrees(),
                    data.position.longitude_degrees(),
                );
                change.execute(
                    "UPDATE waypoint SET revision = revision + 1, name = ?2, latitude = ?3,
                 longitude = ?4, note = ?5, extras = ?6 WHERE id = ?1",
                    params![
                        id.as_str(),
                        data.name,
                        latitude,
                        longitude,
                        data.note,
                        route::extras::encode(&data.extras)
                    ],
                )?;
                extent::waypoint(change, id, data.position)?;
                if points == Points::Move {
                    // Only the routes of which a point changes.
                    change.execute(
                        "UPDATE route SET revision = revision + 1 WHERE id IN (
                     SELECT route FROM route_point WHERE waypoint = ?1
                     AND (name != ?2 OR latitude != ?3 OR longitude != ?4))",
                        params![id.as_str(), data.name, latitude, longitude],
                    )?;
                    change.execute(
                        "UPDATE route_point SET name = ?2, latitude = ?3, longitude = ?4
                     WHERE waypoint = ?1",
                        params![id.as_str(), data.name, latitude, longitude],
                    )?;
                    extent::routes_of(change, id)?;
                }
                Ok(Saved {
                    id: id.clone(),
                    revision: revision + 1,
                    data: data.clone(),
                })
            },
        )?)
    }

    fn replace_route(
        &mut self,
        id: &Id,
        revision: u64,
        data: &Route,
    ) -> Result<Saved<Route>, LibraryError> {
        check_route(data).map_err(LibraryError::Invalid)?;
        Ok(store::change(
            &mut self.connection,
            |change| -> Result<_, Failure> {
                let saved =
                    find_route(change, id)?.ok_or_else(|| LibraryError::NotFound(id.clone()))?;
                seen(revision, saved.revision)?;
                change.execute(
                    "UPDATE route SET revision = revision + 1, name = ?2, note = ?3, extras = ?4,
                     profile = ?5 WHERE id = ?1",
                    params![
                        id.as_str(),
                        data.name,
                        data.note,
                        route::extras::encode(&data.extras),
                        data.profile
                    ],
                )?;
                change.execute("DELETE FROM route_point WHERE route = ?1", [id.as_str()])?;
                insert_points(change, id, data)?;
                Ok(Saved {
                    id: id.clone(),
                    revision: revision + 1,
                    data: data.clone(),
                })
            },
        )?)
    }

    fn add_track(&mut self, data: &Track) -> Result<Saved<Track>, LibraryError> {
        self.add_track_in_steps(data, &mut |_| {})
    }

    fn rename_track(&mut self, id: &Id, revision: u64, name: &str) -> Result<u64, LibraryError> {
        check_track_name(name).map_err(LibraryError::Invalid)?;
        Ok(store::change(
            &mut self.connection,
            |change| -> Result<_, Failure> {
                let saved: Option<i64> = change
                    .query_row(
                        "SELECT revision FROM track WHERE id = ?1 AND whole",
                        [id.as_str()],
                        |row| row.get(0),
                    )
                    .optional()?;
                let saved = saved.ok_or_else(|| LibraryError::NotFound(id.clone()))?;
                seen(
                    revision,
                    u64::try_from(saved).map_err(|_| damaged("revision"))?,
                )?;
                change.execute(
                    "UPDATE track SET revision = revision + 1, name = ?2 WHERE id = ?1",
                    params![id.as_str(), name],
                )?;
                Ok(revision + 1)
            },
        )?)
    }

    fn thin_track(
        &mut self,
        id: &Id,
        revision: u64,
        rule: &Thinning,
    ) -> Result<Thinned, LibraryError> {
        thin::track(&mut self.connection, id, revision, rule)
    }

    fn finish_track(&mut self) -> Result<(), LibraryError> {
        store::change(&mut self.connection, |change| -> Result<_, Failure> {
            extent::close(change)?;
            change.execute("UPDATE track SET current = 0 WHERE current", [])?;
            Ok(())
        })
        .map_err(LibraryError::from)
    }

    fn delete(&mut self, id: &Id) -> Result<(), LibraryError> {
        self.delete_in_steps(id, &mut |_| {})
    }

    fn import(&mut self, gpx: &[u8]) -> Result<Report, LibraryError> {
        let read = if rtz::is_rtz(gpx) {
            rtz::read
        } else {
            gpx::read
        };
        let file = read(gpx).map_err(|why| LibraryError::Refused(why.to_string()))?;
        let mut report = store::change(&mut self.connection, |change| -> Result<_, Failure> {
            let mut report = Report {
                skipped: file.skipped.clone(),
                dropped: file.dropped,
                ..Report::default()
            };
            let waypoints = import_waypoints(change, &file.waypoints, &mut report)?;
            import_routes(change, &file.routes, &waypoints, &mut report)?;
            Ok(report)
        })?;
        self.import_tracks(file.tracks, &mut report)?;
        Ok(report)
    }
}

#[cfg(test)]
mod tests;
