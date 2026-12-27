//! Adding and taking away a track in parts (SPEC-0163, criteria 14 to 17).
//!
//! A track can have millions of points. Written in one change it would hold every other writer out,
//! the engine's current track among them, so it is written, and taken away, a part at a time, each
//! part a change of its own. Until it is whole, and from the moment it is being taken away,
//! `track.whole` is 0 and no operation knows of it.
//!
//! Whoever writes or removes parts holds [`LOCK`] shared. What the lock's holders left behind, when
//! their process ended, is removed by [`tidy`] once it can take the lock alone.

use std::fs::{File, TryLockError};
use std::path::Path;
use std::time::Duration;

use engine_api::{Id, LibraryError, LoggedPoint, Track};
use geodesy::Position;
use route::extent::chunks;
use rusqlite::{Connection, OptionalExtension, Transaction, params};

use super::extent::{self, TrackRows};
use super::{Failure, damaged, insert_track, new_id};
use crate::store;

/// The file, in the data directory, that is locked while parts are written or removed.
const LOCK: &str = "library.lock";

/// The most points that one change writes or removes: about 0.1 s of holding the database on an x86
/// cloud machine, so that a machine many times slower stays within the busy timeout.
const PART: usize = 20_000;

/// The time between two parts. It is longer than the longest sleep of a writer that SQLite has
/// waiting (100 ms), so that every one of them tries again while the database is free.
const PAUSE: Duration = Duration::from_millis(110);

fn lock_file(data: &Path) -> Result<File, Failure> {
    File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(data.join(LOCK))
        .map_err(|error| failed(&error))
}

fn failed(error: &dyn std::fmt::Display) -> Failure {
    Failure(LibraryError::Failed(format!("{LOCK}: {error}")))
}

/// Says that parts are being written or removed, for as long as the file is held.
fn working(data: &Path) -> Result<File, Failure> {
    let file = lock_file(data)?;
    file.lock_shared().map_err(|error| failed(&error))?;
    Ok(file)
}

/// The points of one chunk that no chunk before has, with what is saved of them.
struct Part<'a> {
    /// The first and last point of the chunk, counted through the track.
    range: (i64, i64),
    segment: i64,
    places: Vec<Position>,
    /// The sequence number of the first of `points`.
    seq: i64,
    points: &'a [LoggedPoint],
    tolerances: Vec<f64>,
}

fn number(value: usize) -> Result<i64, Failure> {
    i64::try_from(value).map_err(|_| damaged("track"))
}

/// The chunks of a track in order, each worked out as it is asked for.
fn parts(track: &Track) -> impl Iterator<Item = Result<Part<'_>, Failure>> {
    let starts = track.segments.iter().scan(0, |before, segment| {
        let start = *before;
        *before += segment.len();
        Some(start)
    });
    track
        .segments
        .iter()
        .zip(starts)
        .enumerate()
        .flat_map(|(segment, (points, start))| {
            chunks(points.len()).map(move |(first, last)| {
                let places: Vec<Position> = points[first..=last]
                    .iter()
                    .map(|point| point.position)
                    .collect();
                // The first point of a chunk after the first is the last of the one before.
                let new = if first == 0 { 0 } else { first + 1 };
                let mut tolerances = extent::tolerances(&places);
                tolerances.drain(..new - first);
                Ok(Part {
                    range: (number(start + first)?, number(start + last)?),
                    segment: number(segment)?,
                    places,
                    seq: number(start + new)?,
                    points: &points[new..=last],
                    tolerances,
                })
            })
        })
}

fn write(change: &Transaction<'_>, line: &TrackRows<'_>, part: &[Part<'_>]) -> Result<(), Failure> {
    let mut insert = change.prepare(
        "INSERT INTO track_point (id, segment, latitude, longitude, time, tolerance)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    for chunk in part {
        for (seq, (point, tolerance)) in
            (chunk.seq..).zip(chunk.points.iter().zip(&chunk.tolerances))
        {
            insert.execute(params![
                line.row(seq),
                chunk.segment,
                point.position.latitude_degrees(),
                point.position.longitude_degrees(),
                point.time,
                tolerance
            ])?;
        }
        extent::chunk(change, line.id, chunk.range, &chunk.places)?;
    }
    Ok(())
}

/// Adds a track, calling `between` with the number of points written so far after each part but the
/// last, when the database is free.
pub(super) fn add(
    connection: &mut Connection,
    data: &Path,
    track: &Track,
    between: &mut dyn FnMut(u64),
) -> Result<Id, Failure> {
    // What was left costs room only, so it does not stop this add.
    let _ = tidy(connection, data);
    let working = working(data)?;
    let id = new_id(connection)?;
    let added = add_parts(connection, &id, track, between);
    drop(working);
    if added.is_err() {
        // What cannot be removed now is removed later.
        let _ = tidy(connection, data);
    }
    added.map(|()| id)
}

fn add_parts(
    connection: &mut Connection,
    id: &Id,
    track: &Track,
    between: &mut dyn FnMut(u64),
) -> Result<(), Failure> {
    let mut parts = parts(track).peekable();
    let mut n = None;
    let mut written = 0;
    loop {
        // Worked out before the database is held.
        let mut part = Vec::new();
        let mut points = 0;
        while points < PART
            && let Some(chunk) = parts.next()
        {
            let chunk = chunk?;
            points += chunk.points.len();
            part.push(chunk);
        }
        let last = parts.peek().is_none();
        store::change(connection, |change| -> Result<_, Failure> {
            let n = match n {
                Some(n) => n,
                None => *n.insert(insert_track(change, id, &track.name, false, false)?),
            };
            write(change, &TrackRows::new(id.as_str(), n), &part)?;
            if last {
                change.execute("UPDATE track SET whole = 1 WHERE n = ?1", [n])?;
            }
            Ok(())
        })?;
        if last {
            return Ok(());
        }
        written += points;
        between(u64::try_from(written).unwrap_or(u64::MAX));
        std::thread::sleep(PAUSE);
    }
}

/// Removes up to one part of a track, and the track itself once nothing is left of it. Says how many
/// points went, and whether that was all.
fn remove_part(change: &Transaction<'_>, line: &TrackRows<'_>) -> Result<(usize, bool), Failure> {
    let (low, high) = line.rows();
    let points = change.execute(
        "DELETE FROM track_point WHERE id IN
         (SELECT id FROM track_point WHERE id BETWEEN ?1 AND ?2 LIMIT ?3)",
        params![low, high, number(PART)?],
    )?;
    let boxes = PART / route::extent::CHUNK;
    let removed = change.execute(
        "DELETE FROM extent WHERE id IN (SELECT id FROM extent WHERE track = ?1 LIMIT ?2)",
        params![line.id, number(boxes)?],
    )?;
    let done = points < PART && removed < boxes;
    if done {
        change.execute("DELETE FROM track WHERE n = ?1", [line.n])?;
    }
    Ok((points, done))
}

/// Takes away a track that is not whole, a part at a time, after `first` has had its say in the
/// first change. The caller holds the lock.
fn remove(
    connection: &mut Connection,
    line: &TrackRows<'_>,
    first: impl FnOnce(&Transaction<'_>) -> Result<(), Failure>,
    between: &mut dyn FnMut(u64),
) -> Result<(), Failure> {
    let mut first = Some(first);
    let mut removed = 0;
    loop {
        let (points, done) = store::change(connection, |change| -> Result<_, Failure> {
            if let Some(first) = first.take() {
                first(change)?;
            }
            remove_part(change, line)
        })?;
        if done {
            return Ok(());
        }
        removed += points;
        between(u64::try_from(removed).unwrap_or(u64::MAX));
        std::thread::sleep(PAUSE);
    }
}

/// Deletes the track with the id, if there is one, and says whether there was.
pub(super) fn delete(
    connection: &mut Connection,
    data: &Path,
    id: &Id,
    between: &mut dyn FnMut(u64),
) -> Result<bool, Failure> {
    let found: Option<i64> = connection
        .query_row(
            "SELECT n FROM track WHERE id = ?1 AND whole",
            [id.as_str()],
            |row| row.get(0),
        )
        .optional()?;
    let Some(n) = found else {
        return Ok(false);
    };
    let _working = working(data)?;
    let hide = |change: &Transaction<'_>| {
        let hidden = change.execute(
            "UPDATE track SET whole = 0, current = 0 WHERE n = ?1 AND whole",
            [n],
        )?;
        (hidden == 1)
            .then_some(())
            .ok_or_else(|| LibraryError::NotFound(id.clone()).into())
    };
    remove(connection, &TrackRows::new(id.as_str(), n), hide, between)?;
    Ok(true)
}

/// Removes what an add or a delete left when its process ended. Does nothing while one is running.
pub(super) fn tidy(connection: &mut Connection, data: &Path) -> Result<(), Failure> {
    const LEFT: &str = "SELECT n, id FROM track WHERE NOT whole LIMIT 1";
    let left = |connection: &Connection| {
        connection
            .query_row(LEFT, [], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })
            .optional()
    };
    if left(connection)?.is_none() {
        return Ok(());
    }
    let alone = lock_file(data)?;
    match alone.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Ok(()),
        Err(TryLockError::Error(error)) => return Err(failed(&error)),
    }
    while let Some((n, id)) = left(connection)? {
        remove(connection, &TrackRows::new(&id, n), |_| Ok(()), &mut |_| {})?;
    }
    Ok(())
}
