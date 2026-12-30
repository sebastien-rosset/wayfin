//! Adding and taking away a track in parts (SPEC-0163, criteria 14 to 17).
//!
//! A track can have millions of points. Written in one change it would hold every other writer out,
//! the engine's current track among them, so it is written, and taken away, a part at a time, each
//! part a change of its own. Until it is whole, and from the moment it is being taken away,
//! `track.whole` is 0 and no operation knows of it.
//!
//! Whoever writes or removes parts holds [`LOCK`] shared. A track that is not whole while nobody
//! holds it was left by a process that ended or a delete that could not finish: [`tidy`] notes which
//! those are while it has the lock alone, and then removes them as any delete does.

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

/// About the most points that one change writes or removes (an add takes whole chunks), and the most
/// boxes that one removes: about 50 ms of holding the database on an x86 cloud machine, so that a
/// machine many times slower stays within the busy timeout.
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

/// Adds a track, under the id asked for or a new one, calling `between` with the number of points written so far after each part but the
/// last, when the database is free.
pub(super) fn add(
    connection: &mut Connection,
    data: &Path,
    track: &Track,
    id: Option<Id>,
    between: &mut dyn FnMut(u64),
) -> Result<Id, Failure> {
    let working = working(data)?;
    let id = match id {
        Some(id) => id,
        None => new_id(connection)?,
    };
    let added = add_parts(connection, &id, track, between);
    if added.is_err() {
        // What cannot be removed now is removed later.
        let _ = discard(connection, &id);
    }
    drop(working);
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
        for chunk in parts.by_ref() {
            let chunk = chunk?;
            points += chunk.points.len();
            part.push(chunk);
            if points >= PART {
                break;
            }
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
/// points and boxes went, and whether that was all.
fn remove_part(change: &Transaction<'_>, line: &TrackRows<'_>) -> Result<(usize, bool), Failure> {
    let (low, high) = line.rows();
    let points = change.execute(
        "DELETE FROM track_point WHERE id IN
         (SELECT id FROM track_point WHERE id BETWEEN ?1 AND ?2 LIMIT ?3)",
        params![low, high, number(PART)?],
    )?;
    // A track of many short segments has as many boxes as points.
    change.execute(
        "DELETE FROM extent WHERE id IN (SELECT id FROM extent WHERE track = ?1 LIMIT ?2)",
        params![line.id, number(PART)?],
    )?;
    let more: bool = change.query_row(
        "SELECT EXISTS(SELECT 1 FROM track_point WHERE id BETWEEN ?1 AND ?2)
             OR EXISTS(SELECT 1 FROM extent WHERE track = ?3)",
        params![low, high, line.id],
        |row| row.get(0),
    )?;
    let done = !more;
    if done {
        change.execute("DELETE FROM track WHERE n = ?1", [line.n])?;
    }
    Ok((points, done))
}

/// Takes away what is left of a track that is not whole, a part at a time, while `between` says to
/// go on.
fn remove(
    connection: &mut Connection,
    line: &TrackRows<'_>,
    between: &mut dyn FnMut(u64) -> bool,
) -> Result<(), Failure> {
    let mut removed = 0;
    loop {
        let (points, done) = store::change(connection, |change| remove_part(change, line))?;
        removed += points;
        if done || !between(u64::try_from(removed).unwrap_or(u64::MAX)) {
            return Ok(());
        }
        std::thread::sleep(PAUSE);
    }
}

/// Takes away what an add that failed had written.
fn discard(connection: &mut Connection, id: &Id) -> Result<(), Failure> {
    let found: Option<i64> = connection
        .query_row(
            "SELECT n FROM track WHERE id = ?1 AND NOT whole",
            [id.as_str()],
            |row| row.get(0),
        )
        .optional()?;
    match found {
        Some(n) => remove(connection, &TrackRows::new(id.as_str(), n), &mut |_| true),
        None => Ok(()),
    }
}

/// Deletes the track with the id, if there is one, and says whether there was. It is deleted from
/// the moment it is hidden: what cannot be removed after that is left for [`tidy`].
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
    let line = TrackRows::new(id.as_str(), n);
    // The first part goes with the hiding, so that a short track is gone in one change.
    let (removed, done) = store::change(connection, |change| -> Result<_, Failure> {
        let hidden = change.execute(
            "UPDATE track SET whole = 0, current = 0 WHERE n = ?1 AND whole",
            [n],
        )?;
        if hidden != 1 {
            return Err(LibraryError::NotFound(id.clone()).into());
        }
        remove_part(change, &line)
    })?;
    if !done {
        let removed = u64::try_from(removed).unwrap_or(u64::MAX);
        between(removed);
        std::thread::sleep(PAUSE);
        let _ = remove(connection, &line, &mut |more| {
            between(removed.saturating_add(more));
            true
        });
    }
    Ok(true)
}

/// The tracks that nobody is writing or removing and that are not whole.
fn left(connection: &Connection, data: &Path) -> Result<Vec<(i64, String)>, Failure> {
    const LEFT: &str = "SELECT n, id FROM track WHERE NOT whole";
    if !connection.prepare(LEFT)?.exists([])? {
        return Ok(Vec::new());
    }
    let alone = lock_file(data)?;
    match alone.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Ok(Vec::new()),
        Err(TryLockError::Error(error)) => return Err(failed(&error)),
    }
    // Read while nobody else is at work; nobody takes these up again.
    let mut statement = connection.prepare(LEFT)?;
    let found = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(found)
}

/// Removes what an add or a delete left when its process ended, while `go_on` says so.
pub(super) fn tidy(
    connection: &mut Connection,
    data: &Path,
    go_on: &mut dyn FnMut() -> bool,
) -> Result<(), Failure> {
    let left = left(connection, data)?;
    if left.is_empty() {
        return Ok(());
    }
    let _working = working(data)?;
    for (n, id) in left {
        if !go_on() {
            break;
        }
        remove(connection, &TrackRows::new(&id, n), &mut |_| go_on())?;
    }
    Ok(())
}
