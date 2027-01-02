//! Taking away the points of a track that add nothing to its shape (SPEC-0371).

use engine_api::{Id, Invalid, LibraryError, Thinned, Thinning};
use rusqlite::{Connection, OptionalExtension, params};

use super::extent::TrackRows;
use super::{Failure, damaged, seen};
use crate::store;

/// The smallest and largest tolerance that may be asked for, in metres.
const TOLERANCE: std::ops::RangeInclusive<f64> = 0.1..=1000.0;

pub(super) fn track(
    connection: &mut Connection,
    id: &Id,
    revision: u64,
    rule: &Thinning,
) -> Result<Thinned, LibraryError> {
    if !TOLERANCE.contains(&rule.tolerance) {
        return Err(LibraryError::Invalid(Invalid("tolerance")));
    }
    if rule.keep_every == 0 {
        return Err(LibraryError::Invalid(Invalid("time between points")));
    }
    Ok(store::change(connection, |change| -> Result<_, Failure> {
        let found: Option<(i64, i64)> = change
            .query_row(
                "SELECT revision, n FROM track WHERE id = ?1 AND whole",
                [id.as_str()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let (saved, n) = found.ok_or_else(|| LibraryError::NotFound(id.clone()))?;
        let saved = u64::try_from(saved).map_err(|_| damaged("revision"))?;
        seen(revision, saved)?;
        let gone = choose(change, &TrackRows::new(id.as_str(), n), rule)?;
        let mut delete = change.prepare("DELETE FROM track_point WHERE id = ?1")?;
        for row in &gone {
            delete.execute(params![row])?;
        }
        let revision = if gone.is_empty() {
            saved
        } else {
            change.execute(
                "UPDATE track SET revision = revision + 1 WHERE id = ?1",
                [id.as_str()],
            )?;
            saved + 1
        };
        Ok(Thinned {
            removed: u64::try_from(gone.len()).map_err(|_| damaged("track"))?,
            revision,
        })
    })?)
}

/// A point as far as thinning asks.
#[derive(Clone, Copy)]
struct Row {
    id: i64,
    segment: i64,
    time: Option<i64>,
    /// May go: it adds nothing to the shape and is old enough.
    spare: bool,
}

/// The rows of the points to take away.
fn choose(
    connection: &Connection,
    line: &TrackRows<'_>,
    rule: &Thinning,
) -> Result<Vec<i64>, Failure> {
    // The ends of a segment and a part that has no tolerances yet are never spare: theirs is
    // infinite or null.
    let mut statement = connection.prepare(
        "SELECT id, segment, time, coalesce(tolerance < ?3, 0) FROM track_point
         WHERE id BETWEEN ?1 AND ?2 ORDER BY id",
    )?;
    let (first, last) = line.rows();
    let mut rows = statement.query(params![first, last, rule.tolerance])?;
    let every = i64::from(rule.keep_every) * 1000;
    let mut gone = Vec::new();
    // The point that is looked at waits for the one after it, which says how long the track would
    // be without a point if this one went.
    let mut held: Option<Row> = None;
    let mut kept: Option<(i64, Option<i64>)> = None;
    loop {
        let next = match rows.next()? {
            Some(row) => {
                let time: Option<i64> = row.get(2)?;
                let old = rule
                    .before
                    .is_none_or(|before| time.is_some_and(|time| time < before));
                Some(Row {
                    id: row.get(0)?,
                    segment: row.get(1)?,
                    time,
                    spare: row.get::<_, bool>(3)? && old,
                })
            }
            None => None,
        };
        if let Some(point) = held {
            let inside = kept.is_some_and(|(segment, _)| segment == point.segment)
                && next.is_some_and(|next| next.segment == point.segment);
            let long = match (kept.and_then(|(_, time)| time), next.and_then(|n| n.time)) {
                (Some(before), Some(after)) => after.saturating_sub(before) > every,
                _ => false,
            };
            if point.spare && inside && !long {
                gone.push(point.id);
            } else {
                kept = Some((point.segment, point.time));
            }
        }
        match next {
            Some(next) => held = Some(next),
            None => return Ok(gone),
        }
    }
}
