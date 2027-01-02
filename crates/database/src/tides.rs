//! The tide stations of a data directory (SPEC-0256): each with its constants.

use std::path::Path;

use engine_api::{Position, TideError, TideKind, TideStation};
use envstore::harmonic::{Line, Offsets, Shift};
use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};

use crate::store::{self, Store, Unusable};

/// The store's file in the data directory.
pub const FILE: &str = "tides.sqlite";

/// One constituent of a station as it is kept.
#[derive(Debug, Clone, PartialEq)]
pub struct Term {
    /// Its name.
    pub name: String,
    /// Its amplitude, m or m/s.
    pub amplitude: f64,
    /// Its Greenwich phase, radians.
    pub phase: f64,
    /// What it is, where it is not one of SPEC-0255's.
    pub line: Option<Line>,
}

/// A station as it is kept.
#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    /// What is said of it.
    pub station: TideStation,
    /// The mean level or flow, m or m/s.
    pub mean: f64,
    /// Its constituents.
    pub constituents: Vec<Term>,
    /// Mean high water above the datum, m, where the source states it (SPEC-0283).
    pub high_water: Option<f64>,
    /// A subordinate station's offsets; the constants are then its reference's (SPEC-0342).
    pub offsets: Option<Offsets>,
}

/// A height station and the levels that a route check counts from.
#[derive(Debug, Clone, PartialEq)]
pub struct HeightStation {
    /// What is said of it.
    pub station: TideStation,
    /// Its mean level above its datum, m.
    pub mean: f64,
    /// Mean high water above its datum, m, where the source states it.
    pub high_water: Option<f64>,
}

const STORE: Store = Store {
    file: FILE,
    backup: "tides.backup.sqlite",
    version: 5,
    shrinks: false,
    checked: true,
    // `flood` is null for a tide station.
    waits: store::BUSY,
    schema: "
        CREATE TABLE meta (changes INTEGER NOT NULL);
        INSERT INTO meta VALUES (0);
        CREATE TABLE station (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            latitude REAL NOT NULL,
            longitude REAL NOT NULL,
            mean REAL NOT NULL,
            flood REAL,
            depth REAL,
            datum TEXT,
            attribution TEXT,
            high_water REAL,
            reference TEXT,
            offsets TEXT);
        CREATE TABLE constituent (
            station TEXT NOT NULL REFERENCES station ON DELETE CASCADE,
            name TEXT NOT NULL,
            amplitude REAL NOT NULL,
            phase REAL NOT NULL,
            line TEXT,
            PRIMARY KEY (station, name));
        CREATE TABLE fetched (area TEXT PRIMARY KEY, version TEXT NOT NULL);
    ",
};

#[cfg(test)]
mod tests;

const COLUMNS: &str =
    "id, name, latitude, longitude, mean, flood, depth, datum, attribution, reference";

/// The tide store.
#[derive(Debug)]
pub struct Tides {
    connection: Connection,
}

struct Failure(TideError);

impl From<rusqlite::Error> for Failure {
    fn from(error: rusqlite::Error) -> Self {
        Self::from(Unusable::from(error))
    }
}

impl From<Unusable> for Failure {
    fn from(error: Unusable) -> Self {
        Self(match error {
            Unusable::Unreadable(why) => TideError::Unreadable(why),
            Unusable::Busy(why) | Unusable::Failed(why) => TideError::Failed(why),
        })
    }
}

/// A station and its mean, from a row of [`COLUMNS`]; `None` where the place is not one.
fn row(row: &Row<'_>) -> rusqlite::Result<Option<(TideStation, f64)>> {
    let flood: Option<f64> = row.get(5)?;
    let depth: Option<f64> = row.get(6)?;
    let Ok(position) = Position::from_degrees(row.get(2)?, row.get(3)?) else {
        return Ok(None);
    };
    let station = TideStation {
        id: row.get(0)?,
        name: row.get(1)?,
        position,
        kind: flood.map_or(TideKind::Height, |flood| TideKind::Stream { flood, depth }),
        datum: row.get(7)?,
        attribution: row.get(8)?,
        reference: row.get(9)?,
    };
    Ok(Some((station, row.get(4)?)))
}

fn damaged() -> Failure {
    Failure(TideError::Unreadable("a damaged station".to_owned()))
}

/// Offsets as their column holds them.
fn written_offsets(offsets: &Offsets) -> String {
    let shift = |s: &Shift| serde_json::json!([s.time, s.value]);
    match offsets {
        Offsets::Tide { high, low, ratio } => {
            serde_json::json!({ "high": shift(high), "low": shift(low), "ratio": ratio })
        }
        Offsets::Stream {
            before_flood,
            flood,
            before_ebb,
            ebb,
        } => serde_json::json!({
            "before_flood": before_flood,
            "flood": shift(flood),
            "before_ebb": before_ebb,
            "ebb": shift(ebb),
        }),
    }
    .to_string()
}

fn read_offsets(text: &str) -> Option<Offsets> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let shift = |key: &str| {
        let pair = value.get(key)?;
        Some(Shift {
            time: pair.get(0)?.as_i64()?,
            value: pair.get(1)?.as_f64()?,
        })
    };
    if let Some(ratio) = value.get("ratio") {
        return Some(Offsets::Tide {
            high: shift("high")?,
            low: shift("low")?,
            ratio: ratio.as_bool()?,
        });
    }
    Some(Offsets::Stream {
        before_flood: value.get("before_flood")?.as_i64()?,
        flood: shift("flood")?,
        before_ebb: value.get("before_ebb")?.as_i64()?,
        ebb: shift("ebb")?,
    })
}

/// A line as its column holds it.
fn written(line: &Line) -> String {
    serde_json::json!({ "doodson": line.doodson, "members": line.members }).to_string()
}

fn read_line(text: &str) -> Option<Line> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    Some(Line {
        doodson: serde_json::from_value(value.get("doodson")?.clone()).ok()?,
        members: serde_json::from_value(value.get("members")?.clone()).ok()?,
    })
}

fn put_one(transaction: &Transaction<'_>, kept: &Kept) -> Result<(), Failure> {
    let Kept {
        station,
        mean,
        constituents,
        high_water,
        offsets,
    } = kept;
    let (flood, depth) = match station.kind {
        TideKind::Height => (None, None),
        TideKind::Stream { flood, depth } => (Some(flood), depth),
    };
    transaction.execute("DELETE FROM station WHERE id = ?1", [&station.id])?;
    transaction
        .prepare(&format!(
            "INSERT INTO station ({COLUMNS}, high_water, offsets)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)"
        ))?
        .execute(params![
            station.id,
            station.name,
            station.position.latitude_degrees(),
            station.position.longitude_degrees(),
            mean,
            flood,
            depth,
            station.datum,
            station.attribution,
            station.reference,
            high_water,
            offsets.as_ref().map(written_offsets)
        ])?;
    let mut insert = transaction.prepare("INSERT INTO constituent VALUES (?1, ?2, ?3, ?4, ?5)")?;
    for term in constituents {
        insert.execute(params![
            station.id,
            term.name,
            term.amplitude,
            term.phase,
            term.line.as_ref().map(written)
        ])?;
    }
    Ok(())
}

impl Tides {
    /// Opens the store of a data directory, making an empty one when there is none.
    ///
    /// # Errors
    ///
    /// When it cannot be read; it is left as it is.
    pub fn open(data: &Path) -> Result<Self, TideError> {
        store::open(data, &STORE)
            .map(|connection| Self { connection })
            .map_err(|error| Failure::from(error).0)
    }

    /// Keeps stations, each in place of what was kept under its id: all of them or none.
    ///
    /// # Errors
    ///
    /// When the store fails.
    pub fn put(&mut self, stations: &[Kept]) -> Result<(), TideError> {
        store::change(&mut self.connection, |transaction| {
            stations
                .iter()
                .try_for_each(|kept| put_one(transaction, kept))
        })
        .map_err(|error: Failure| error.0)
    }

    /// The database release last imported by a download of an area.
    ///
    /// # Errors
    ///
    /// When the store fails.
    pub fn fetched(&self, area: &str) -> Result<Option<String>, TideError> {
        self.connection
            .query_row(
                "SELECT version FROM fetched WHERE area = ?1",
                [area],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| Failure::from(error).0)
    }

    /// Records the release that a download of an area imported.
    ///
    /// # Errors
    ///
    /// When the store fails.
    pub fn note_fetched(&mut self, area: &str, version: &str) -> Result<(), TideError> {
        store::change(&mut self.connection, |transaction| {
            transaction.execute(
                "INSERT OR REPLACE INTO fetched VALUES (?1, ?2)",
                [area, version],
            )?;
            Ok(())
        })
        .map_err(|error: Failure| error.0)
    }

    /// Removes the stations of these ids and says how many there were. When any was, what was
    /// recorded as fetched is forgotten, so that a download brings them back.
    ///
    /// # Errors
    ///
    /// When the store fails.
    pub fn remove(&mut self, ids: &[String]) -> Result<usize, TideError> {
        let mut removed = 0;
        store::change(&mut self.connection, |transaction| {
            removed = 0;
            let mut delete = transaction.prepare("DELETE FROM station WHERE id = ?1")?;
            for id in ids {
                removed += delete.execute([id])?;
            }
            if removed > 0 {
                transaction.execute("DELETE FROM fetched", [])?;
            }
            Ok(())
        })
        .map_err(|error: Failure| error.0)?;
        Ok(removed)
    }

    /// Every height station with constants of its own, with its mean level and mean high water, by id.
    ///
    /// # Errors
    ///
    /// When the store fails.
    pub fn heights(&self) -> Result<Vec<HeightStation>, TideError> {
        let read = || -> Result<Vec<HeightStation>, Failure> {
            let mut query = self.connection.prepare(&format!(
                "SELECT {COLUMNS}, high_water FROM station
                 WHERE flood IS NULL AND offsets IS NULL ORDER BY id"
            ))?;
            query
                .query_map([], |found| Ok((row(found)?, found.get(10)?)))?
                .map(|found| {
                    let (station, high_water) = found?;
                    let (station, mean) = station.ok_or_else(damaged)?;
                    Ok(HeightStation {
                        station,
                        mean,
                        high_water,
                    })
                })
                .collect()
        };
        read().map_err(|error| error.0)
    }

    /// Every station, by id.
    ///
    /// # Errors
    ///
    /// When the store fails.
    pub fn stations(&self) -> Result<Vec<TideStation>, TideError> {
        let read = || -> Result<Vec<TideStation>, Failure> {
            let mut query = self
                .connection
                .prepare(&format!("SELECT {COLUMNS} FROM station ORDER BY id"))?;
            query
                .query_map([], row)?
                .map(|found| found?.map(|(station, _)| station).ok_or_else(damaged))
                .collect()
        };
        read().map_err(|error| error.0)
    }

    /// The station of an id and its constants.
    ///
    /// # Errors
    ///
    /// When the store fails.
    pub fn station(&self, id: &str) -> Result<Option<Kept>, TideError> {
        let read = || -> Result<Option<Kept>, Failure> {
            let found = self
                .connection
                .query_row(
                    &format!("SELECT {COLUMNS} FROM station WHERE id = ?1"),
                    [id],
                    row,
                )
                .optional()?;
            let Some(found) = found else {
                return Ok(None);
            };
            let (station, mean) = found.ok_or_else(damaged)?;
            let (high_water, offsets): (Option<f64>, Option<String>) = self.connection.query_row(
                "SELECT high_water, offsets FROM station WHERE id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            let offsets = offsets
                .map(|text| read_offsets(&text).ok_or_else(damaged))
                .transpose()?;
            let mut query = self.connection.prepare(
                "SELECT name, amplitude, phase, line FROM constituent WHERE station = ?1
                 ORDER BY name",
            )?;
            let mut rows = query.query([id])?;
            let mut constituents = Vec::new();
            while let Some(row) = rows.next()? {
                let line: Option<String> = row.get(3)?;
                let line = line
                    .map(|text| read_line(&text).ok_or_else(damaged))
                    .transpose()?;
                constituents.push(Term {
                    name: row.get(0)?,
                    amplitude: row.get(1)?,
                    phase: row.get(2)?,
                    line,
                });
            }
            Ok(Some(Kept {
                station,
                mean,
                constituents,
                high_water,
                offsets,
            }))
        };
        read().map_err(|error| error.0)
    }
}
