//! The route and waypoint library, `library.db` (SPEC-0103).

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};

use geodesy::Position;
use route::gpx::{self, Item};
use route::library::{Id, Invalid, Leg, LegMethod, Route, RoutePoint, Saved, Waypoint};
use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};

use crate::store::{self, Store, Unusable};

/// The file of the library in the data directory.
pub const FILE: &str = "library.db";
/// The whole copy of it.
pub const BACKUP: &str = "library.backup.db";

const STORE: Store = Store {
    file: FILE,
    backup: BACKUP,
    version: 1,
    schema: "
        CREATE TABLE meta(changes INTEGER NOT NULL);
        INSERT INTO meta VALUES (0);
        CREATE TABLE waypoint(
            id TEXT PRIMARY KEY,
            revision INTEGER NOT NULL,
            name TEXT NOT NULL,
            latitude REAL NOT NULL,
            longitude REAL NOT NULL,
            note TEXT NOT NULL);
        CREATE TABLE route(
            id TEXT PRIMARY KEY,
            revision INTEGER NOT NULL,
            name TEXT NOT NULL,
            note TEXT NOT NULL);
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
            PRIMARY KEY (route, seq));
        CREATE INDEX route_point_waypoint ON route_point(waypoint);",
};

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
    /// The export would be larger than a file that can be imported.
    TooLarge,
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
            Self::TooLarge => f.write_str("too much for one file: export fewer at a time"),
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
pub struct Library {
    connection: Connection,
    data: PathBuf,
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Unusable::from(error).into()
    }
}

impl From<Unusable> for Error {
    fn from(unusable: Unusable) -> Self {
        match unusable {
            Unusable::Unreadable(why) => Self::Unreadable(why),
            Unusable::Busy(why) | Unusable::Failed(why) => Self::Failed(why),
        }
    }
}

/// A saved value that is not what the library writes.
fn damaged(what: &str) -> Error {
    Error::Unreadable(format!("a saved {what} is not valid"))
}

fn position(latitude: f64, longitude: f64) -> Result<Position, Error> {
    Position::from_degrees(latitude, longitude).map_err(|_| damaged("position"))
}

fn id(text: &str) -> Result<Id, Error> {
    Id::parse(text).ok_or_else(|| damaged("id"))
}

fn new_id(connection: &Connection) -> Result<Id, Error> {
    let text: String =
        connection.query_row("SELECT lower(hex(randomblob(16)))", [], |row| row.get(0))?;
    id(&text)
}

const WAYPOINT: &str = "SELECT id, revision, name, latitude, longitude, note FROM waypoint";

type WaypointRow = (String, i64, String, f64, f64, String);

fn waypoint_row(row: &Row<'_>) -> rusqlite::Result<WaypointRow> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
    ))
}

fn saved_waypoint(row: WaypointRow) -> Result<Saved<Waypoint>, Error> {
    let (key, revision, name, latitude, longitude, note) = row;
    Ok(Saved {
        id: id(&key)?,
        revision: u64::try_from(revision).map_err(|_| damaged("revision"))?,
        data: Waypoint {
            name,
            position: position(latitude, longitude)?,
            note,
        },
    })
}

fn find_waypoint(connection: &Connection, key: &Id) -> Result<Option<Saved<Waypoint>>, Error> {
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

fn all_waypoints(connection: &Connection) -> Result<Vec<Saved<Waypoint>>, Error> {
    let mut statement = connection.prepare(&format!("{WAYPOINT} ORDER BY rowid"))?;
    let rows = statement.query_map([], waypoint_row)?;
    rows.map(|row| saved_waypoint(row?)).collect()
}

fn points(connection: &Connection, route: &Id) -> Result<Vec<RoutePoint>, Error> {
    let mut statement = connection.prepare(
        "SELECT latitude, longitude, name, waypoint, great_circle, arrival_radius, cross_track_limit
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
        });
    }
    Ok(found)
}

fn find_route(connection: &Connection, key: &Id) -> Result<Option<Saved<Route>>, Error> {
    let found: Option<(i64, String, String)> = connection
        .query_row(
            "SELECT revision, name, note FROM route WHERE id = ?1",
            [key.as_str()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((revision, name, note)) = found else {
        return Ok(None);
    };
    Ok(Some(Saved {
        id: key.clone(),
        revision: u64::try_from(revision).map_err(|_| damaged("revision"))?,
        data: Route {
            name,
            note,
            points: points(connection, key)?,
        },
    }))
}

/// The ids of the routes, in the order they were added.
fn route_ids(connection: &Connection) -> Result<Vec<Id>, Error> {
    let mut statement = connection.prepare("SELECT id FROM route ORDER BY rowid")?;
    let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
    rows.map(|row| id(&row?)).collect()
}

fn insert_waypoint(change: &Transaction<'_>, key: &Id, data: &Waypoint) -> Result<(), Error> {
    change.execute(
        "INSERT INTO waypoint VALUES (?1, 1, ?2, ?3, ?4, ?5)",
        params![
            key.as_str(),
            data.name,
            data.position.latitude_degrees(),
            data.position.longitude_degrees(),
            data.note
        ],
    )?;
    Ok(())
}

fn insert_points(change: &Transaction<'_>, route: &Id, data: &Route) -> Result<(), Error> {
    let mut insert =
        change.prepare("INSERT INTO route_point VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)")?;
    let mut known = change.prepare("SELECT 1 FROM waypoint WHERE id = ?1")?;
    for (seq, point) in (0i64..).zip(&data.points) {
        if let Some(waypoint) = &point.waypoint
            && !known.exists([waypoint.as_str()])?
        {
            return Err(Error::Invalid(Invalid("waypoint")));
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
        ])?;
    }
    Ok(())
}

fn insert_route(change: &Transaction<'_>, key: &Id, data: &Route) -> Result<(), Error> {
    change.execute(
        "INSERT INTO route VALUES (?1, 1, ?2, ?3)",
        params![key.as_str(), data.name, data.note],
    )?;
    insert_points(change, key, data)
}

/// That the saved revision is the one the caller saw.
fn seen(revision: u64, saved: u64) -> Result<(), Error> {
    (revision == saved)
        .then_some(())
        .ok_or(Error::Changed { revision: saved })
}

/// Raises the revision of every route with a point that came from the waypoint.
fn touch_routes(change: &Transaction<'_>, waypoint: &Id) -> Result<(), Error> {
    change.execute(
        "UPDATE route SET revision = revision + 1
         WHERE id IN (SELECT route FROM route_point WHERE waypoint = ?1)",
        [waypoint.as_str()],
    )?;
    Ok(())
}

/// Whether a waypoint or a route has the id: they share the ids, so that one names one thing.
fn taken(connection: &Connection, key: &Id) -> Result<bool, Error> {
    Ok(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM waypoint WHERE id = ?1)
             OR EXISTS(SELECT 1 FROM route WHERE id = ?1)",
        [key.as_str()],
        |row| row.get(0),
    )?)
}

/// What a waypoint holds, as a key.
fn fields(data: &Waypoint) -> (String, u64, u64, String) {
    (
        data.name.clone(),
        data.position.latitude_degrees().to_bits(),
        data.position.longitude_degrees().to_bits(),
        data.note.clone(),
    )
}

/// The id a thing of a file is added with: its own, unless something else has it.
fn id_for(
    change: &Transaction<'_>,
    of_file: Option<&Id>,
    name: &str,
    report: &mut Report,
) -> Result<Id, Error> {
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
) -> Result<HashMap<Id, Id>, Error> {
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
) -> Result<(), Error> {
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
    pub fn open(data: &Path) -> Result<Self, Error> {
        let library = Self {
            connection: store::open(data, &STORE)?,
            data: data.to_owned(),
        };
        let _ = library.backup();
        Ok(library)
    }

    /// The waypoints, in the order they were added.
    ///
    /// # Errors
    ///
    /// When the database fails.
    pub fn waypoints(&self) -> Result<Vec<Saved<Waypoint>>, Error> {
        all_waypoints(&self.connection)
    }

    /// The routes, in the order they were added.
    ///
    /// # Errors
    ///
    /// When the database fails.
    pub fn routes(&self) -> Result<Vec<Summary>, Error> {
        // One view of the database, whatever another process writes meanwhile.
        let read = self.connection.unchecked_transaction()?;
        let mut found = Vec::new();
        for key in route_ids(&read)? {
            if let Some(route) = find_route(&read, &key)? {
                found.push(Summary {
                    id: route.id,
                    revision: route.revision,
                    points: route.data.points.len(),
                    length: route.data.length(),
                    name: route.data.name,
                });
            }
        }
        Ok(found)
    }

    /// One waypoint.
    ///
    /// # Errors
    ///
    /// When there is none with this id.
    pub fn waypoint(&self, id: &Id) -> Result<Saved<Waypoint>, Error> {
        find_waypoint(&self.connection, id)?.ok_or_else(|| Error::NotFound(id.clone()))
    }

    /// One route.
    ///
    /// # Errors
    ///
    /// When there is none with this id.
    pub fn route(&self, id: &Id) -> Result<Saved<Route>, Error> {
        let read = self.connection.unchecked_transaction()?;
        find_route(&read, id)?.ok_or_else(|| Error::NotFound(id.clone()))
    }

    /// Saves a new waypoint.
    ///
    /// # Errors
    ///
    /// When a field is not valid.
    pub fn add_waypoint(&mut self, data: &Waypoint) -> Result<Saved<Waypoint>, Error> {
        data.check().map_err(Error::Invalid)?;
        store::change(&mut self.connection, |change| {
            let id = new_id(change)?;
            insert_waypoint(change, &id, data)?;
            Ok(Saved {
                id,
                revision: 1,
                data: data.clone(),
            })
        })
    }

    /// Saves a new route.
    ///
    /// # Errors
    ///
    /// When a field is not valid, or a point names a waypoint that is not saved.
    pub fn add_route(&mut self, data: &Route) -> Result<Saved<Route>, Error> {
        data.check().map_err(Error::Invalid)?;
        store::change(&mut self.connection, |change| {
            let id = new_id(change)?;
            insert_route(change, &id, data)?;
            Ok(Saved {
                id,
                revision: 1,
                data: data.clone(),
            })
        })
    }

    /// Replaces a waypoint.
    ///
    /// # Errors
    ///
    /// When `revision` is not the saved one, or a field is not valid.
    pub fn replace_waypoint(
        &mut self,
        id: &Id,
        revision: u64,
        data: &Waypoint,
        points: Points,
    ) -> Result<Saved<Waypoint>, Error> {
        data.check().map_err(Error::Invalid)?;
        store::change(&mut self.connection, |change| {
            let saved = find_waypoint(change, id)?.ok_or_else(|| Error::NotFound(id.clone()))?;
            seen(revision, saved.revision)?;
            let (latitude, longitude) = (
                data.position.latitude_degrees(),
                data.position.longitude_degrees(),
            );
            change.execute(
                "UPDATE waypoint SET revision = revision + 1, name = ?2, latitude = ?3,
                 longitude = ?4, note = ?5 WHERE id = ?1",
                params![id.as_str(), data.name, latitude, longitude, data.note],
            )?;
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
            }
            Ok(Saved {
                id: id.clone(),
                revision: revision + 1,
                data: data.clone(),
            })
        })
    }

    /// Replaces a route.
    ///
    /// # Errors
    ///
    /// When `revision` is not the saved one, or a field is not valid.
    pub fn replace_route(
        &mut self,
        id: &Id,
        revision: u64,
        data: &Route,
    ) -> Result<Saved<Route>, Error> {
        data.check().map_err(Error::Invalid)?;
        store::change(&mut self.connection, |change| {
            let saved = find_route(change, id)?.ok_or_else(|| Error::NotFound(id.clone()))?;
            seen(revision, saved.revision)?;
            change.execute(
                "UPDATE route SET revision = revision + 1, name = ?2, note = ?3 WHERE id = ?1",
                params![id.as_str(), data.name, data.note],
            )?;
            change.execute("DELETE FROM route_point WHERE route = ?1", [id.as_str()])?;
            insert_points(change, id, data)?;
            Ok(Saved {
                id: id.clone(),
                revision: revision + 1,
                data: data.clone(),
            })
        })
    }

    /// Deletes a waypoint or a route. Route points that came from a waypoint stay, without the link.
    ///
    /// # Errors
    ///
    /// When there is nothing with this id.
    pub fn delete(&mut self, id: &Id) -> Result<(), Error> {
        store::change(&mut self.connection, |change| {
            if change.execute("DELETE FROM route WHERE id = ?1", [id.as_str()])? > 0 {
                return Ok(());
            }
            touch_routes(change, id)?;
            change.execute(
                "UPDATE route_point SET waypoint = NULL WHERE waypoint = ?1",
                [id.as_str()],
            )?;
            if change.execute("DELETE FROM waypoint WHERE id = ?1", [id.as_str()])? == 0 {
                return Err(Error::NotFound(id.clone()));
            }
            Ok(())
        })
    }

    /// Adds what a GPX file holds, all of it in one change.
    ///
    /// # Errors
    ///
    /// When the database fails.
    pub fn import(&mut self, file: &gpx::Document) -> Result<Report, Error> {
        store::change(&mut self.connection, |change| {
            let mut report = Report {
                skipped: file.skipped.clone(),
                tracks: file.tracks,
                dropped: file.dropped,
                ..Report::default()
            };
            let waypoints = import_waypoints(change, &file.waypoints, &mut report)?;
            import_routes(change, &file.routes, &waypoints, &mut report)?;
            Ok(report)
        })
    }

    /// The GPX document of the chosen things, or of all when none is chosen.
    ///
    /// # Errors
    ///
    /// When there is nothing with one of the ids.
    pub fn export(&self, ids: &[Id]) -> Result<String, Error> {
        let read = self.connection.unchecked_transaction()?;
        let (mut waypoints, mut routes) = (Vec::new(), Vec::new());
        if ids.is_empty() {
            waypoints = all_waypoints(&read)?;
            for key in route_ids(&read)? {
                routes.extend(find_route(&read, &key)?);
            }
        }
        for key in ids {
            if let Some(waypoint) = find_waypoint(&read, key)? {
                waypoints.push(waypoint);
            } else {
                routes.push(find_route(&read, key)?.ok_or_else(|| Error::NotFound(key.clone()))?);
            }
        }
        // Whatever is exported can be imported again.
        let points = waypoints.len() + routes.iter().map(|r| r.data.points.len()).sum::<usize>();
        if points > gpx::MAX_FILE_POINTS {
            return Err(Error::TooLarge);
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
        (text.len() <= gpx::MAX_BYTES)
            .then_some(text)
            .ok_or(Error::TooLarge)
    }

    /// Replaces the copy with the library as it is, if it changed since the last one.
    ///
    /// # Errors
    ///
    /// When the copy cannot be made; the older one stays.
    pub fn backup(&self) -> Result<(), Error> {
        Ok(store::copy(&self.connection, &self.data, &STORE)?)
    }
}
