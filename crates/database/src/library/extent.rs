//! The boxes of what is in the library, and the search by area (SPEC-0163).
//!
//! Each box is a row of `extent`, which says what it holds, and one of the same id in the R*-tree
//! `extent_box`. A trigger takes the box away with its row, and a row goes with its thing.

use std::collections::BTreeSet;

use engine_api::{Area, Id, LegMethod, LibraryError, LoggedPoint, Named, RoutePoint, Within};
use geodesy::Position;
use route::extent::{CHUNK, chunks, extents, spans};
use route::simplify::{Line, Point, rank};
use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, Transaction, params, params_from_iter};

use super::{Failure, WAYPOINT, damaged, id, points, position, saved_waypoint, waypoint_row};

/// What a box holds part of: a column of `extent`.
#[derive(Debug, Clone, Copy)]
enum Kind {
    Waypoint,
    Route,
    Track,
}

impl Kind {
    fn column(self) -> &'static str {
        match self {
            Self::Waypoint => "waypoint",
            Self::Route => "route",
            Self::Track => "track",
        }
    }
}

/// A saved track: its id, and its `n`, from which the rows of its points are numbered.
#[derive(Debug, Clone, Copy)]
pub(super) struct TrackRows<'a> {
    pub(super) id: &'a str,
    pub(super) n: i64,
}

impl<'a> TrackRows<'a> {
    pub(super) fn new(id: &'a str, n: i64) -> Self {
        Self { id, n }
    }

    /// The row of point `seq`.
    pub(super) fn row(self, seq: i64) -> i64 {
        (self.n << 32) + seq
    }

    /// Which point of the track a row is.
    pub(super) fn seq(self, row: i64) -> i64 {
        row - (self.n << 32)
    }

    /// The first and last row that can be a point of the track.
    pub(super) fn rows(self) -> (i64, i64) {
        (self.row(0), self.row(i64::from(u32::MAX)))
    }
}

/// Saves the boxes of one chunk of a thing, or of a waypoint.
fn add(
    change: &Transaction<'_>,
    kind: Kind,
    key: &str,
    range: Option<(i64, i64)>,
    places: &[Position],
    legs: Option<&[LegMethod]>,
) -> Result<(), Failure> {
    let mut row = change.prepare(&format!(
        "INSERT INTO extent ({}, first, last) VALUES (?1, ?2, ?3)",
        kind.column()
    ))?;
    let mut boxed = change.prepare("INSERT INTO extent_box VALUES (?1, ?2, ?3, ?4, ?5)")?;
    for found in extents(places, legs) {
        row.execute(params![
            key,
            range.map(|range| range.0),
            range.map(|range| range.1)
        ])?;
        boxed.execute(params![
            change.last_insert_rowid(),
            found.south,
            found.north,
            found.west,
            found.east
        ])?;
    }
    Ok(())
}

fn clear(change: &Transaction<'_>, kind: Kind, key: &str) -> Result<(), Failure> {
    change.execute(
        &format!("DELETE FROM extent WHERE {} = ?1", kind.column()),
        [key],
    )?;
    Ok(())
}

fn number(value: usize) -> Result<i64, Failure> {
    i64::try_from(value).map_err(|_| damaged("track"))
}

/// Saves the box of a waypoint in place of the one it had.
pub(super) fn waypoint(change: &Transaction<'_>, key: &Id, at: Position) -> Result<(), Failure> {
    clear(change, Kind::Waypoint, key.as_str())?;
    add(change, Kind::Waypoint, key.as_str(), None, &[at], None)
}

/// Saves the boxes of a route in place of those it had.
pub(super) fn route(
    change: &Transaction<'_>,
    key: &Id,
    route: &[RoutePoint],
) -> Result<(), Failure> {
    clear(change, Kind::Route, key.as_str())?;
    let places: Vec<Position> = route.iter().map(|point| point.position).collect();
    let legs: Vec<LegMethod> = route.iter().skip(1).map(|point| point.leg.method).collect();
    for (first, last) in chunks(places.len()) {
        add(
            change,
            Kind::Route,
            key.as_str(),
            Some((number(first)?, number(last)?)),
            &places[first..=last],
            legs.get(first..last),
        )?;
    }
    Ok(())
}

/// Saves the boxes again of every route with a point that came from the waypoint.
pub(super) fn routes_of(change: &Transaction<'_>, waypoint: &Id) -> Result<(), Failure> {
    let mut statement =
        change.prepare("SELECT DISTINCT route FROM route_point WHERE waypoint = ?1")?;
    let keys = statement
        .query_map([waypoint.as_str()], |row| row.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    for key in keys {
        let key = id(&key)?;
        route(change, &key, &points(change, &key)?)?;
    }
    Ok(())
}

/// The tolerance of each point of one chunk of a track, the chunk being the line.
pub(super) fn tolerances(places: &[Position]) -> Vec<f64> {
    let points: Vec<Point> = places
        .iter()
        .map(|&position| Point {
            position,
            time: None,
        })
        .collect();
    let line = Line {
        points: &points,
        legs: None,
    };
    rank(&line, &[])
}

/// Works out the tolerances of a chunk that is complete, whose first point is `first`.
fn value(
    change: &Transaction<'_>,
    line: &TrackRows<'_>,
    first: i64,
    places: &[Position],
) -> Result<(), Failure> {
    // A shared end keeps no limit, which it has from either chunk.
    let mut set = change.prepare("UPDATE track_point SET tolerance = ?2 WHERE id = ?1")?;
    for (seq, tolerance) in (first..).zip(tolerances(places)) {
        set.execute(params![line.row(seq), tolerance])?;
    }
    Ok(())
}

/// Saves the boxes of a chunk of a track, from point `range.0` to point `range.1`.
pub(super) fn chunk(
    change: &Transaction<'_>,
    track: &str,
    range: (i64, i64),
    places: &[Position],
) -> Result<(), Failure> {
    add(change, Kind::Track, track, Some(range), places, None)
}

/// The positions of the points of a track from `first` to `last`.
fn places(
    connection: &Connection,
    line: &TrackRows<'_>,
    (first, last): (i64, i64),
) -> Result<Vec<Position>, Failure> {
    let mut statement = connection.prepare(
        "SELECT latitude, longitude FROM track_point WHERE id BETWEEN ?1 AND ?2 ORDER BY id",
    )?;
    let mut rows = statement.query(params![line.row(first), line.row(last)])?;
    let mut found = Vec::new();
    while let Some(row) = rows.next()? {
        found.push(position(row.get(0)?, row.get(1)?)?);
    }
    Ok(found)
}

/// The first and last point of the last chunk of a track.
fn last_chunk(connection: &Connection, track: &str) -> Result<Option<(i64, i64)>, Failure> {
    Ok(connection
        .query_row(
            "SELECT first, last FROM extent WHERE track = ?1 ORDER BY first DESC LIMIT 1",
            [track],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?)
}

/// Whether a chunk has all the points it may have, and so has its tolerances.
fn full((first, last): (i64, i64)) -> Result<bool, Failure> {
    Ok(last - first + 1 >= number(CHUNK)?)
}

/// Takes point `seq`, which was just added to the current track, into its boxes.
pub(super) fn grow(
    change: &Transaction<'_>,
    line: &TrackRows<'_>,
    seq: i64,
    new_segment: bool,
) -> Result<(), Failure> {
    let track = line.id;
    let first = match last_chunk(change, track)? {
        None => seq,
        // The chunk before ends with its segment.
        Some(chunk) if new_segment => {
            if !full(chunk)? {
                value(change, line, chunk.0, &places(change, line, chunk)?)?;
            }
            seq
        }
        Some(chunk) if full(chunk)? => chunk.1,
        Some((first, _)) => {
            change.execute(
                "DELETE FROM extent WHERE track = ?1 AND first = ?2",
                params![track, first],
            )?;
            first
        }
    };
    let chunk = places(change, line, (first, seq))?;
    add(change, Kind::Track, track, Some((first, seq)), &chunk, None)?;
    if full((first, seq))? {
        value(change, line, first, &chunk)?;
    }
    Ok(())
}

/// Ends the chunk of the current track that is being made.
pub(super) fn close(change: &Transaction<'_>) -> Result<(), Failure> {
    let current: Option<(String, i64)> = change
        .query_row("SELECT id, n FROM track WHERE current LIMIT 1", [], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .optional()?;
    if let Some((track, n)) = current
        && let Some(chunk) = last_chunk(change, &track)?
    {
        let line = TrackRows::new(&track, n);
        value(change, &line, chunk.0, &places(change, &line, chunk)?)?;
    }
    Ok(())
}

/// A query for the ids of the boxes that meet the area, and its values, numbered from `?1`.
fn hits(area: &Area) -> (String, Vec<Value>) {
    let mut parts = Vec::new();
    let mut values = Vec::new();
    for span in spans(area) {
        let n = values.len();
        parts.push(format!(
            "SELECT id FROM extent_box
             WHERE south <= ?{} AND north >= ?{} AND west <= ?{} AND east >= ?{}",
            n + 1,
            n + 2,
            n + 3,
            n + 4
        ));
        values.extend([span.north, span.south, span.east, span.west].map(Value::Real));
    }
    (parts.join(" UNION "), values)
}

/// The routes or tracks of which a box meets the area, in the order they were added.
fn named(connection: &Connection, kind: Kind, area: &Area) -> Result<Vec<Named>, Failure> {
    let (hits, values) = hits(area);
    let table = kind.column();
    let whole = match kind {
        Kind::Track => "whole AND",
        Kind::Waypoint | Kind::Route => "",
    };
    // `+rowid` keeps the database from reading every row in order to have them in order.
    let mut statement = connection.prepare(&format!(
        "SELECT id, revision, name FROM {table}
         WHERE {whole} id IN (SELECT {table} FROM extent WHERE id IN ({hits}))
         ORDER BY +rowid"
    ))?;
    let mut rows = statement.query(params_from_iter(values))?;
    let mut found = Vec::new();
    while let Some(row) = rows.next()? {
        found.push(Named {
            id: id(&row.get::<_, String>(0)?)?,
            revision: u64::try_from(row.get::<_, i64>(1)?).map_err(|_| damaged("revision"))?,
            name: row.get(2)?,
        });
    }
    Ok(found)
}

pub(super) fn within(connection: &Connection, area: &Area) -> Result<Within, Failure> {
    let (hits, values) = hits(area);
    let mut statement = connection.prepare(&format!(
        "{WAYPOINT} WHERE id IN (SELECT waypoint FROM extent WHERE id IN ({hits}))
         ORDER BY +rowid"
    ))?;
    let waypoints = statement
        .query_map(params_from_iter(values), waypoint_row)?
        .map(|row| saved_waypoint(row?))
        .collect::<Result<_, _>>()?;
    Ok(Within {
        waypoints,
        routes: named(connection, Kind::Route, area)?,
        tracks: named(connection, Kind::Track, area)?,
    })
}

pub(super) fn track_lines(
    connection: &Connection,
    key: &Id,
    area: &Area,
    tolerance: f64,
) -> Result<Vec<Vec<LoggedPoint>>, Failure> {
    let n: Option<i64> = connection
        .query_row(
            "SELECT n FROM track WHERE id = ?1 AND whole",
            [key.as_str()],
            |row| row.get(0),
        )
        .optional()?;
    let Some(n) = n else {
        return Err(LibraryError::NotFound(key.clone()).into());
    };
    let line = TrackRows::new(key.as_str(), n);
    let (hits, mut values) = hits(area);
    values.push(Value::Text(key.as_str().to_owned()));
    let mut statement = connection.prepare(&format!(
        "SELECT first, last FROM extent WHERE id IN ({hits}) AND track = ?{}",
        values.len()
    ))?;
    // In order, and once each, though a chunk over 180° has two boxes.
    let chunks = statement
        .query_map(params_from_iter(values), |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
        })?
        .collect::<Result<BTreeSet<_>, _>>()?;
    let mut runs: Vec<(i64, i64)> = Vec::new();
    for (first, last) in chunks {
        match runs.last_mut() {
            // They share a point, so one line goes on into the other.
            Some(run) if run.1 == first => run.1 = last,
            _ => runs.push((first, last)),
        }
    }
    let mut statement = connection.prepare(
        "SELECT latitude, longitude, time FROM track_point
         WHERE id BETWEEN ?1 AND ?2
         AND (?3 = 0 OR tolerance IS NULL OR tolerance > ?3)
         ORDER BY id",
    )?;
    // The ends of a chunk have no limit, and stay at any tolerance.
    let tolerance = tolerance.min(f64::MAX);
    let mut lines = Vec::new();
    for (first, last) in runs {
        let mut rows = statement.query(params![line.row(first), line.row(last), tolerance])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(LoggedPoint {
                position: position(row.get(0)?, row.get(1)?)?,
                time: row.get(2)?,
            });
        }
        lines.push(found);
    }
    Ok(lines)
}
